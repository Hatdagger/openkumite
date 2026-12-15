//! A costume's cloths (skirts, coat tails, Tengu's fan feathers): the `.dat` type 2 records (ok_doa2_converter's
//! `models/char/<id>.cloth.json`), a grid of points per cloth, rows hanging from anchor points in columns, moved each
//! frame as SLUS_200.71's 0x22E4E0 does (0x22DD78 when the physics is reset: the block's flag bit 1), and written to
//! their chunk's vertices as 0x22D530 does. Only drawing reads them: they never feed the fight's rules.

use super::chains::{add3, collide, floor, resize, sub3, xyz, Shape};
use super::commands::Side;
use super::ground::Ground;
use super::vmath::{atan2, cos16, div, sin16, Mat};
use serde_json::Value;

/// A point (0x40 bytes): its start, its segment (to the next column's point), its last move and its last pull.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub pos: [f32; 4],
    pub off: [f32; 4],
    pub vel: [f32; 4],
    pub last: [f32; 4],
}

/// A row (the state's +0x40 + 0x20 i): its way out of the anchor in the bone's space (+0), its segments' length
/// (+0x18) and its points (+0x14: the anchor's column 0, then one a column; the last only placed).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub dir: [f32; 4],
    pub len: f32,
    pub pts: Vec<Point>,
}

/// A cloth (0x22D8F8 copies the record into the player's cloth state, 0x290 bytes at 0x447F40 + 0x5D00 p).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cloth {
    /// +0 0: the rows close in a ring (the last next to the first), +1 the bone (0x0F the held item's matrix), +2 drawn
    /// by itself, +3 its chunk, +4 the rows moved (flag 4 drops the last for column 0), +5 the columns, +6 the row
    /// the open rows' constraints meet at, +7 the flags (1 anchors by bones, 4 the seam, 0x10 the end rows collide,
    /// 0x20 anchors at vertices, 0x40 the constraints push apart too)
    pub ring: u8,
    pub bone: usize,
    pub drawn: bool,
    pub chunk: usize,
    pub n: usize,
    pub cols: usize,
    pub mid: usize,
    pub flags: u8,
    /// +8 the rows' length (when their own is 99.0), +0xC the fall, +0x10 how much of its place a point keeps, +0x14
    /// the damping, +0x18 / +0x1C a row's way out (across, down), +0x20 its decay per column, +0x24 the stiffness,
    /// +0x28 the wind's scale, +0x2C the cap of a point's move
    pub gravity: f32,
    pub inertia: f32,
    pub damping: f32,
    pub decay: f32,
    pub stiffness: f32,
    pub wind: f32,
    pub cap: f32,
    /// +0x240: per column the rows' distance kept
    pub rest: Vec<f32>,
    /// +0x270: the anchor points (in the bone's space; flag 1: one with x >= 99.0 switches to the bone 4 on), flag
    /// 0x20: the anchor vertices' places (+0x288's)
    pub anchors: Vec<[f32; 3]>,
    pub at_verts: Vec<[f32; 3]>,
    /// +0x278: the shapes the rows are kept out of
    pub shapes: Vec<Shape>,
    pub rows: Vec<Row>,
    /// per row and column 1..C the costume glb's vertices of that point (0x22D530's places, +0x274)
    pub verts: Vec<Vec<Vec<u32>>>,
    /// on bone 0x0F: the held item's bone, place and turns (x, y, z)
    pub held: Option<(usize, [f32; 3], [i32; 3])>,
    /// 0x22CA50's lists after the writer, each vertex as the glb's: the normals it clears, the triangles that add to
    /// them, the copies (the source, then where it goes); none in packs before them
    pub normals: [Vec<Vec<Vec<u32>>>; 3],
}

/// A costume's cloths and the capsules' and ellipsoids' history (0x461FC0 + 0x1F40 p: 0x20 bytes a collision test, in
/// the order of one frame's tests; only while [64E270] is set).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cloths {
    pub cloths: Vec<Cloth>,
    pub history: Vec<[[f32; 4]; 2]>,
}

/// The matrices a cloth reads: the bones (0x48C4E0 + 0x5C0 p), their inverses (0x48DBE0 + 0x5C0 p, bones 0..14) and the
/// held item's (0x45EAB0, None when not drawn this frame: [64E244] 0).
pub struct Body<'a> {
    pub bones: &'a [Mat; 23],
    pub inv: &'a [Mat],
    pub held: Option<Mat>,
}

impl Body<'_> {
    fn m(&self, b: usize) -> Mat {
        if b == 15 {
            self.held.unwrap_or(Mat::IDENTITY)
        } else {
            self.bones.get(b).copied().unwrap_or(Mat::IDENTITY)
        }
    }

    fn inv(&self, b: usize) -> Mat {
        // shortcut: the held item's inverse (0x379830 when it is scaled) taken as a rigid one; no cloth shape is on it
        if b == 15 {
            self.held.map_or(Mat::IDENTITY, |m| m.rigid_inverse())
        } else {
            self.inv.get(b).copied().unwrap_or(Mat::IDENTITY)
        }
    }
}

fn scale(v: [f32; 4], k: f32) -> [f32; 4] {
    [v[0] * k, v[1] * k, v[2] * k, v[3]]
}

/// The VU's ((x² + y²) + z²).
fn dot(v: [f32; 4]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]
}

/// VRSQRT / RSQRT.S: 1 / sqrt(|s|) rounded once, f32::MAX at 0.
fn rsqrt(s: f32) -> f32 {
    let r = f64::from(s).abs().sqrt();
    if r != 0.0 {
        (1.0 / r) as f32
    } else {
        f32::MAX
    }
}

/// t clamped to [0, 1] as the collision tests do (c.olt.s both ways).
fn unit(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

/// The end of a capsule's axis (`lo`, `hi`): how far `v` is past it, 0 within.
fn past(v: f32, lo: f32, hi: f32) -> f32 {
    if hi < v {
        v - hi
    } else if v < lo {
        v - lo
    } else {
        0.0
    }
}

/// The history's entry `k` (0x461FC0 + 0x20 k) as a test restores it (0 before any).
fn kept(history: &[[[f32; 4]; 2]], k: usize) -> [[f32; 4]; 2] {
    history.get(k).copied().unwrap_or_default()
}

/// One frame's history of the tests (gp-0x4704: the place, [64E270]: whether they keep it).
struct Log<'a> {
    on: bool,
    at: usize,
    history: &'a mut Vec<[[f32; 4]; 2]>,
}

impl Log<'_> {
    /// 0x22F668 / 0x22FAA0: the segment's ends (x, y, z; `all`: w too) kept at the next place.
    fn keep(&mut self, a: [f32; 4], b: [f32; 4], all: bool) {
        if !self.on {
            return;
        }
        if self.history.len() <= self.at {
            self.history.resize(self.at + 1, Default::default());
        }
        let e = &mut self.history[self.at];
        for (d, s) in e.iter_mut().zip([a, b]) {
            d[..3].copy_from_slice(&s[..3]);
            if all {
                d[3] = s[3];
            }
        }
        self.at += 1;
    }
}

/// 0x22F6B8: the segment `a`..`b` (in the shape's space) pushed out of the sphere `p` (centre p0..p2, radius p3) at
/// its nearest point; whether it moved.
fn sphere(a: &mut [f32; 4], b: &mut [f32; 4], p: &[f32; 6]) -> bool {
    let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let (cx, cy, cz) = (a[0] - p[0], a[1] - p[1], a[2] - p[2]);
    if dx == 0.0 && dy == 0.0 && dz == 0.0 {
        return false;
    }
    let num = (dx * cx + dy * cy) + dz * cz;
    let den = (dx * dx + dy * dy) + dz * dz;
    let t = unit(div(-num, den));
    let (y, x, z) = (cy + dy * t, cx + dx * t, cz + dz * t);
    let dist = ((x * x + y * y) + z * z).abs().sqrt();
    if !(dist < p[3]) {
        return false;
    }
    let k = if dist == 0.0 { 1.0 } else { div(p[3] - dist, dist) };
    let (mx, my, mz) = (k * x, k * y, k * z);
    a[0] += mx;
    b[0] += mx;
    a[1] += my;
    b[1] += my;
    a[2] += mz;
    b[2] += mz;
    true
}

/// 0x22F140: the segment pushed out of the capsule `p` (axis p0 as an int: 0 x, 1 y, 2 z; centre (p1, p2) on the other
/// two, radius p3, ends p4..p5 on the axis). Lei Fang's [64E270] test restores the last frame's ends (z axis, when the
/// segment crosses its centre one way).
fn capsule(a: &mut [f32; 4], b: &mut [f32; 4], p: &[f32; 6], log: &mut Log) -> bool {
    let mut hit = false;
    match p[0] as i32 {
        0 => 'x: {
            let (z1, y1) = (a[2], a[1]);
            let (dz, cz, cy, dy) = (b[2] - z1, z1 - p[1], y1 - p[2], b[1] - y1);
            if dz == 0.0 && dy == 0.0 {
                break 'x;
            }
            let t = unit(div(-(dz * cz + dy * cy), dz * dz + dy * dy));
            let x1 = a[0];
            let z = cz + dz * t;
            let x = past(x1 + (b[0] - x1) * t, p[4], p[5]);
            let y = cy + dy * t;
            let dist = ((x * x + y * y) + z * z).abs().sqrt();
            if !(dist < p[3]) {
                break 'x;
            }
            let k = if dist == 0.0 { 1.0 } else { div(p[3] - dist, dist) };
            let (mz, mx, my) = (k * z, k * x, k * y);
            (a[2], a[0], a[1]) = (z1 + mz, x1 + mx, y1 + my);
            (b[0], b[1], b[2]) = (b[0] + mx, b[1] + my, b[2] + mz);
            hit = true;
        }
        1 => 'y: {
            let (z1, x1) = (a[2], a[0]);
            let (dz, cx, cz, dx) = (b[2] - z1, x1 - p[1], z1 - p[2], b[0] - x1);
            // (only the z way is tested for none)
            if dz == 0.0 {
                break 'y;
            }
            let t = unit(div(-(dx * cx + dz * cz), dx * dx + dz * dz));
            let y1 = a[1];
            let z = cz + dz * t;
            let y = past(y1 + (b[1] - y1) * t, p[4], p[5]);
            let x = cx + dx * t;
            let dist = ((x * x + y * y) + z * z).abs().sqrt();
            if !(dist < p[3]) {
                break 'y;
            }
            let k = if dist == 0.0 { 1.0 } else { div(p[3] - dist, dist) };
            let (mz, mx, my) = (k * z, k * x, k * y);
            (a[2], a[0], a[1]) = (z1 + mz, x1 + mx, y1 + my);
            (b[0], b[1], b[2]) = (b[0] + mx, b[1] + my, b[2] + mz);
            hit = true;
        }
        2 => 'z: {
            let (x1, y1) = (a[0], a[1]);
            let (dx, cx, cy, dy) = (b[0] - x1, x1 - p[1], y1 - p[2], b[1] - y1);
            if dx == 0.0 && dy == 0.0 {
                break 'z;
            }
            let t = unit(div(-(dx * cx + dy * cy), dx * dx + dy * dy));
            let z1 = a[2];
            let x = cx + dx * t;
            let z = past(z1 + (b[2] - z1) * t, p[4], p[5]);
            let y = cy + dy * t;
            let dist = ((x * x + y * y) + z * z).abs().sqrt();
            if !(dist < p[3]) {
                break 'z;
            }
            if log.on && 0.0 < cx * dy - cy * dx {
                let e = kept(log.history, log.at);
                (a[0], a[1], b[0], b[1]) = (e[0][0], e[0][1], e[1][0], e[1][1]);
            } else {
                let k = if dist == 0.0 { 1.0 } else { div(p[3] - dist, dist) };
                let (mz, mx, my) = (k * z, k * x, k * y);
                (a[2], a[0], a[1]) = (z1 + mz, x1 + mx, y1 + my);
                (b[0], b[1], b[2]) = (b[0] + mx, b[1] + my, b[2] + mz);
            }
            hit = true;
        }
        _ => {}
    }
    log.keep(*a, *b, false);
    hit
}

/// 0x22F850: the segment pushed out of the ellipsoid `p` (centre p0..p2, radii p3..p5), tested as a unit sphere in
/// its scaled space; Lei Fang's [64E270] test restores the last frame's ends.
fn ellipsoid(a: &mut [f32; 4], b: &mut [f32; 4], p: &[f32; 6], log: &mut Log) -> bool {
    let (rx, ry, rz) = (p[3], p[4], p[5]);
    let (x1, y1, z1) = (a[0], a[1], a[2]);
    let dx = div(b[0] - x1, rx);
    let cx = div(x1 - p[0], rx);
    let cy = div(y1 - p[1], ry);
    let dy = div(b[1] - y1, ry);
    let cz = div(z1 - p[2], rz);
    let dz = div(b[2] - z1, rz);
    let mut hit = false;
    'test: {
        if dx == 0.0 && dy == 0.0 && dz == 0.0 {
            break 'test;
        }
        let num = (dx * cx + dy * cy) + dz * cz;
        let den = (dx * dx + dy * dy) + dz * dz;
        let t = unit(div(-num, den));
        let (y, x, z) = (cy + dy * t, cx + dx * t, cz + dz * t);
        let dist = ((x * x + y * y) + z * z).abs().sqrt();
        if !(dist < 1.0) {
            break 'test;
        }
        if log.on && 0.0 < cx * dz - cz * dx {
            [*a, *b] = kept(log.history, log.at);
        } else {
            let k = if dist == 0.0 { 1.0 } else { div(1.0 - dist, dist) };
            let (mx, my, mz) = ((k * x) * rx, (k * y) * ry, (k * z) * rz);
            a[0] = x1 + mx;
            b[0] += mx;
            a[1] += my;
            b[1] += my;
            a[2] += mz;
            b[2] += mz;
        }
        hit = true;
    }
    log.keep(*a, *b, true);
    hit
}

/// 0x22EEC8: two rows' segments (anchors `a1`, `a2`, segments `b1`, `b2`) kept out of the shapes as one quad: each
/// shape tests the line between their ends in its bone's space; after any push both segments point at their moved
/// ends at their own length.
#[allow(clippy::too_many_arguments)]
fn quad(shapes: &[Shape], body: &Body, log: &mut Log, a1: [f32; 4], b1: &mut [f32; 4], a2: [f32; 4], b2: &mut [f32; 4], len1: f32, len2: f32) {
    if shapes.is_empty() {
        return;
    }
    let mut e1 = add3(a1, *b1);
    let mut e2 = add3(a2, *b2);
    let mut hit = false;
    for s in shapes {
        let i = body.inv(s.bone);
        let (mut l1, mut l2) = (i.apply(xyz(e1), 1.0), i.apply(xyz(e2), 1.0));
        let moved = match s.kind {
            3 => sphere(&mut l1, &mut l2, &s.p),
            2 => capsule(&mut l1, &mut l2, &s.p, log),
            _ => ellipsoid(&mut l1, &mut l2, &s.p, log),
        };
        if moved {
            let m = body.m(s.bone);
            (e1, e2) = (m.apply(xyz(l1), 1.0), m.apply(xyz(l2), 1.0));
            hit = true;
        }
    }
    if hit {
        let d1 = sub3(e1, a1);
        let d2 = sub3(e2, a2);
        *b1 = scale(scale(d1, rsqrt(dot(d1))), len1);
        *b2 = scale(scale(d2, rsqrt(dot(d2))), len2);
    }
}

/// 0x22DCD8: two rows' points (anchors `a`, `b`, segments `sa`, `sb`) kept `rest` apart at their ends, half each way
/// (`push`: also when nearer).
fn keep_apart(a: [f32; 4], b: [f32; 4], sa: &mut [f32; 4], sb: &mut [f32; 4], rest: f32, push: bool) {
    let d = sub3(add3(a, *sa), add3(b, *sb));
    let len = dot(d).abs().sqrt();
    if !(rest < len || push) {
        return;
    }
    let k = div((len - rest) * 0.5, len);
    let m = scale(d, k);
    *sa = sub3(*sa, m);
    *sb = add3(*sb, m);
}

impl Cloth {
    /// A `cloth.json` record, its rows set up as 0x22D8F8 does (None: not that shape).
    fn from_json(c: &Value) -> Option<Cloth> {
        let f = |v: &Value| v.as_f64().map(|x| x as f32);
        let u = |v: &Value| v.as_u64().and_then(|x| usize::try_from(x).ok());
        let fs = |v: &Value| v.as_array()?.iter().map(f).collect::<Option<Vec<f32>>>();
        let v3s = |v: &Value| v.as_array()?.iter().map(|p| Some([f(&p[0])?, f(&p[1])?, f(&p[2])?])).collect::<Option<Vec<_>>>();
        let (rows, cols) = (u(&c["rows"])?, u(&c["cols"])?);
        let mid = u(&c["mid"])?;
        let (seg, reach, drop) = (f(&c["seg"])?, f(&c["reach"])?, f(&c["drop"])?);
        let flags = u8::try_from(c["flags"].as_u64()?).ok()?;
        let anchors = v3s(&c["anchors"])?;
        let angles: Vec<u32> = c["angles"].as_array()?.iter().map(|a| a.as_u64().and_then(|a| u32::try_from(a).ok())).collect::<Option<_>>()?;
        let lens = fs(&c["lens"])?;
        let shapes = c["shapes"].as_array()?.iter().map(|s| {
            let p: Vec<f32> = s["p"].as_array()?.iter().map(f).collect::<Option<_>>()?;
            Some(Shape { bone: u(&s["bone"])?, kind: u8::try_from(s["kind"].as_u64()?).ok()?, p: p.try_into().ok()? })
        });
        let lists = |v: &Value| -> Option<Vec<Vec<Vec<u32>>>> {
            v.as_array()?.iter().map(|r| r.as_array()?.iter().map(|p| p.as_array()?.iter().map(|i| i.as_u64().and_then(|i| u32::try_from(i).ok())).collect()).collect()).collect()
        };
        let verts = lists(&c["verts"])?;
        let normals = ["clear", "tris", "copy"].map(|k| lists(&c["normals"][k]).unwrap_or_default());
        // 0x22D8F8: each row's way out of its anchor by its angle (0xFFFFFFFF: the anchor's own, atan2 of two of its
        // axes) and length
        let row = |i: usize| -> Option<Row> {
            let at = anchors.get(i).copied().unwrap_or_default();
            let a = *angles.get(i)?;
            let turn = |y: f32, x: f32| if a == u32::MAX { i32::from(atan2(y, x)) } else { a.wrapping_add(0x4000) as i32 };
            let dir = if flags & 8 != 0 {
                let s = if a == u32::MAX { i32::from(atan2(at[1], at[2])) } else { a as i32 };
                [-drop, reach * sin16(s), reach * cos16(s), 0.0]
            } else if flags & 2 != 0 {
                let s = turn(at[1], at[0]);
                [reach * cos16(s), reach * sin16(s), -drop, 0.0]
            } else {
                let s = turn(at[2], at[0]);
                [reach * cos16(s), -drop, reach * sin16(s), 0.0]
            };
            let len = *lens.get(i)?;
            Some(Row { dir, len: if len == 99.0 { seg } else { len }, pts: vec![Point::default(); cols + 1] })
        };
        let rows_ = (0..rows).map(row).collect::<Option<_>>()?;
        let h = &c["held"];
        let held = (|| Some((u(&h["bone"])?, [f(&h["at"][0])?, f(&h["at"][1])?, f(&h["at"][2])?], [0, 1, 2].map(|i| h["turn"][i].as_i64().unwrap_or(0) as i32))))();
        Some(Cloth {
            ring: u8::try_from(c["ring"].as_u64()?).ok()?,
            bone: u(&c["bone"])?,
            drawn: c["drawn"].as_u64()? != 0,
            chunk: u(&c["chunk"])?,
            n: rows,
            cols,
            mid: if mid == 0xFF { rows >> 1 } else { mid },
            flags,
            gravity: f(&c["gravity"])?,
            inertia: f(&c["inertia"])?,
            damping: f(&c["damping"])?,
            decay: f(&c["decay"])?,
            stiffness: f(&c["stiffness"])?,
            wind: f(&c["wind"])?,
            cap: f(&c["cap"])?,
            rest: fs(&c["rest"])?,
            at_verts: v3s(&c["at_verts"])?,
            anchors,
            shapes: shapes.collect::<Option<_>>()?,
            rows: rows_,
            verts,
            held,
            normals,
        })
        .filter(|c| c.rest.len() >= cols)
    }

    /// The rows' anchors and ways out this frame (`m` the bone's matrix): flag 1 the anchor records, one of x >= 99.0
    /// switching to bone + 4 for the rest (0x22DE60), flag 0x20 the anchor vertices, else the records.
    // shortcut: flag 1's six anchor vertices (0x22D770 writes them into the chunk at +0x288's places) are not drawn;
    // upgrade: export +0x288 for flag 1 (aya01's sleeves)
    fn anchors(&self, body: &Body, m: Mat) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
        let (mut a, mut d) = (Vec::with_capacity(self.rows.len()), Vec::with_capacity(self.rows.len()));
        let mut mat = m;
        let mut k = 0;
        for i in 0..self.n.min(self.rows.len()) {
            let p = if self.flags & 1 != 0 {
                if self.anchors.get(k).is_some_and(|p| 99.0 <= p[0]) {
                    // (the bone table's, 0x45EAB0 not taken for 0x0F)
                    mat = body.bones.get(self.bone + 4).copied().unwrap_or(Mat::IDENTITY);
                    k += 1;
                }
                k += 1;
                self.anchors.get(k - 1)
            } else if self.flags & 0x20 != 0 {
                self.at_verts.get(i)
            } else {
                self.anchors.get(i)
            };
            a.push(mat.apply(p.copied().unwrap_or_default(), 1.0));
            d.push(mat.apply(xyz(self.rows[i].dir), 0.0));
        }
        a.resize(self.rows.len(), [0.0; 4]);
        d.resize(self.rows.len(), [0.0; 4]);
        (a, d)
    }

    /// Flag 4 (0x22E000 / 0x22E8C4): column 0 moves one row fewer (the seam's ends meet in an open sheet), the others
    /// all of them as a ring... read as the game does: +0 and +4 rewritten each column.
    fn seam(&mut self, col: usize, saved: &mut usize) {
        if self.flags & 4 == 0 {
            return;
        }
        if col == 0 {
            *saved = self.n;
            self.ring = 0;
            self.n = self.n.wrapping_sub(1);
        } else if col == 1 {
            self.ring = 1;
            self.n = *saved;
        }
    }

    /// The rows' constraints of a column (0x22E1C0 / 0x22EA78): a ring each row with the one before (the first with the
    /// last); open rows toward +6 from both ends.
    fn constraints(&self, a: &[[f32; 4]], b: &mut [[f32; 4]], rest: f32, push: bool) {
        let n = self.n.min(a.len());
        if n == 0 {
            return;
        }
        if self.ring == 0 {
            let mut prev = n - 1;
            for k in 0..n {
                let (mut sk, mut sp) = (b[k], b[prev]);
                keep_apart(a[k], a[prev], &mut sk, &mut sp, rest, push);
                // (the same row when there is one: the second write wins)
                b[k] = sk;
                b[prev] = sp;
                prev = k;
            }
        } else {
            for k in 0..self.mid.min(n.saturating_sub(1)) {
                let (mut sk, mut sn) = (b[k], b[k + 1]);
                keep_apart(a[k], a[k + 1], &mut sk, &mut sn, rest, push);
                (b[k], b[k + 1]) = (sk, sn);
            }
            for j in (self.mid + 1..n).rev() {
                let (mut sj, mut sp) = (b[j], b[j - 1]);
                keep_apart(a[j], a[j - 1], &mut sj, &mut sp, rest, push);
                (b[j], b[j - 1]) = (sj, sp);
            }
        }
    }

    /// The quads of a column (0x22E170 / 0x22EC74): a ring's rows each with the one before (the first with the
    /// last), open rows each with the next.
    fn quads(&self, body: &Body, log: &mut Log, a: &[[f32; 4]], b: &mut [[f32; 4]]) {
        let n = self.n.min(a.len());
        if n == 0 {
            return;
        }
        let pairs: Vec<(usize, usize)> = if self.ring == 0 { std::iter::once((n - 1, 0)).chain((1..n).map(|k| (k - 1, k))).collect() } else { (1..n).map(|k| (k - 1, k)).collect() };
        for (p, k) in pairs {
            let (mut sp, mut sk) = (b[p], b[k]);
            quad(&self.shapes, body, log, a[p], &mut sp, a[k], &mut sk, self.rows[p].len, self.rows[k].len);
            b[p] = sp;
            b[k] = sk;
        }
    }

    /// A column's points from the anchors `a` and segments `b`, the anchors moved to the segments' ends; flag 4's
    /// column 0 then copies row 0 into the row it left out (0x22E2E0 / 0x22ECD8).
    fn place(&mut self, col: usize, a: &mut [[f32; 4]], b: &mut [[f32; 4]]) {
        let n = self.n.min(a.len());
        for i in 0..n {
            let p = &mut self.rows[i].pts[col];
            (p.pos, p.off) = (a[i], b[i]);
            a[i] = add3(a[i], b[i]);
        }
        if self.flags & 4 != 0 && col == 0 && n < self.rows.len() {
            let first = self.rows[0].pts[0];
            let p = &mut self.rows[n].pts[0];
            (p.pos, p.off) = (first.pos, first.off);
            (a[n], b[n]) = (a[0], b[0]);
        }
    }

    /// 0x22DD78: the rows hanging straight along their ways out from their anchors (`still`: without the fall).
    fn reset(&mut self, body: &Body, g: &Ground, log: &mut Log, still: bool) {
        let push = self.flags & 0x40 != 0;
        if self.cols == 0 {
            return;
        }
        let m = body.m(self.bone);
        let (mut a, mut d) = self.anchors(body, m);
        let mut b = vec![[0.0f32; 4]; a.len()];
        let fl = g.cell_height(m.0[3][0], m.0[3][2]) + f32::from_bits(0x3B03_126F);
        let gravity = if still { 0.0 } else { self.gravity };
        let mut saved = 0;
        for col in 0..self.cols {
            self.seam(col, &mut saved);
            for i in 0..self.n.min(a.len()) {
                let len = self.rows[i].len;
                let p = &mut self.rows[i].pts[col];
                (p.vel[0], p.vel[1], p.vel[2]) = (0.0, 0.0, 0.0);
                (p.last[0], p.last[1], p.last[2]) = (0.0, 0.0, 0.0);
                b[i] = resize([d[i][0], d[i][1] - gravity, d[i][2], b[i][3]], len);
                d[i] = d[i].map(|x| x * self.decay);
                floor(&mut b[i], a[i][1], fl, len);
            }
            self.quads(body, log, &a, &mut b);
            self.constraints(&a, &mut b, self.rest[col], push);
            self.place(col, &mut a, &mut b);
        }
        for i in 0..self.n.min(a.len()) {
            self.rows[i].pts[self.cols].pos = a[i];
        }
    }

    /// 0x22E4E0 for one cloth: each point keeps part of its place against its anchor (capped), falls, takes the wind,
    /// is damped, pulled along its row's way and stiffened toward the column before, at its row's length above the
    /// floor; then the rows kept apart, the end rows out of the shapes (flag 0x10), the quads out of them.
    // shortcut: the wind (0x30C800, as chains::Chains::step) is taken as none
    fn step(&mut self, body: &Body, g: &Ground, log: &mut Log) {
        let push = self.flags & 0x40 != 0;
        if self.cols == 0 {
            return;
        }
        let m = body.m(self.bone);
        let (mut a, mut d) = self.anchors(body, m);
        let mut b = vec![[0.0f32; 4]; a.len()];
        let w = [0.0f32; 4].map(|x| x * self.wind);
        let mut fl = (g.cell_height(m.0[3][0], m.0[3][2]) + f32::from_bits(0x3B03_126F)) + self.cols as f32 * f32::from_bits(0x3A83_126F);
        let mut saved = 0;
        for col in 0..self.cols {
            self.seam(col, &mut saved);
            let mut last_len = 0.0;
            for i in 0..self.n.min(a.len()) {
                let len = self.rows[i].len;
                last_len = len;
                let prev = if col == 0 { d[i] } else { self.rows[i].pts[col - 1].off };
                let p = &mut self.rows[i].pts[col];
                let mut t = scale(sub3(p.pos, a[i]), self.inertia);
                let tz2 = t[2] * t[2];
                let l = ((t[0] * t[0] + t[1] * t[1]) + tz2).abs().sqrt();
                if self.cap < l {
                    t = scale(t, div(self.cap, l));
                }
                t[1] -= self.gravity;
                let e = add3(w, t);
                // (VMUL by a word moved from the FPU: x the damping, y its sign's extension, z the word the VU
                // left there, the move's z squared)
                let v = sub3(add3(e, p.vel), p.last);
                let vy = if self.damping.is_sign_negative() { f32::MAX } else { v[1] * 0.0 };
                let v = [v[0] * self.damping, vy, v[2] * tz2, p.vel[3]];
                p.last = [e[0], e[1], e[2], p.last[3]];
                p.vel = v;
                let s = add3(add3(add3(p.off, e), v), d[i]);
                let k = scale(sub3(prev, p.off), self.stiffness);
                b[i] = resize([k[0] + s[0], k[1] + s[1], k[2] + s[2], s[3]], len);
                d[i] = d[i].map(|x| x * self.decay);
                floor(&mut b[i], a[i][1], fl, len);
            }
            self.constraints(&a, &mut b, self.rest[col], push);
            let n = self.n.min(a.len());
            if self.ring != 0 && self.flags & 0x10 != 0 && n > 0 {
                collide(&self.shapes, body.bones, body.inv, a[0], &mut b[0], last_len);
                collide(&self.shapes, body.bones, body.inv, a[n - 1], &mut b[n - 1], last_len);
            }
            self.quads(body, log, &a, &mut b);
            self.place(col, &mut a, &mut b);
            fl -= f32::from_bits(0x3A83_126F);
        }
        for i in 0..self.n.min(a.len()) {
            self.rows[i].pts[self.cols].pos = a[i];
        }
    }
}

impl Cloths {
    /// A costume's `cloth.json` (none, or not that shape: no cloths).
    pub fn from_json(v: &Value) -> Cloths {
        Cloths { cloths: v.as_array().map(|a| a.iter().filter_map(Cloth::from_json).collect()).unwrap_or_default(), history: Vec::new() }
    }

    /// 0x2315A8's matrix of the held item (0x45EAB0) the cloths hang from: its bone's moved and turned (z, y, x).
    // (mode [64E2F8 + p] stays 0 through VS fights, ee-traced 9000 frames each side: its rest place and scale 1)
    // shortcut: modes 1..4 (easing it and the fan's length: 0x2312B0 / 0x231348) are not ported; 0x235270 sets them by
    // the player's 0x466448 kind and pose outside the fight; port with the intros and wins
    pub fn held(&self, bones: &[Mat; 23]) -> Option<Mat> {
        let (b, at, turn) = self.cloths.iter().find_map(|c| c.held)?;
        let mut m = *bones.get(b)?;
        m.translate(at);
        m.rot_z(turn[2]);
        m.rot_y(turn[1]);
        m.rot_x(turn[0]);
        Some(m)
    }

    /// The points as the game's RAM holds them (per cloth, row and column 0..C: 0x40 bytes, pos, off, vel, last), false
    /// (kept) when `b` is not that many.
    pub fn put(&mut self, b: &[u8]) -> bool {
        if b.len() != 64 * self.cloths.iter().flat_map(|c| &c.rows).map(|r| r.pts.len()).sum::<usize>() {
            return false;
        }
        let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let v = |o: usize| [f(o), f(o + 4), f(o + 8), f(o + 12)];
        for (i, p) in self.cloths.iter_mut().flat_map(|c| &mut c.rows).flat_map(|r| &mut r.pts).enumerate() {
            *p = Point { pos: v(64 * i), off: v(64 * i + 16), vel: v(64 * i + 32), last: v(64 * i + 48) };
        }
        true
    }

    /// 0x22B830..0x22B8C0 for a player (`side` its record): every cloth reset (`reset`: the block's flag bit 1;
    /// characters 0x10, and 0xC in costume 0, without the fall) or moved; a cloth on the held item only while it is
    /// drawn (`body.held`).
    // shortcut: the pause [64E452] (draw only) is not ported, as in chains
    pub fn frame(&mut self, reset: bool, body: &Body, g: &Ground, side: &Side) {
        let still = side.chr == 0x10 || side.chr == 0xC && side.b2 == 0;
        // [64E270]: Lei Fang (0xC) in costumes 0 and 1, state 0xD, action 0xAC
        let lei = side.chr == 0xC && side.b2 < 2 && side.state == 0xD && side.action == 0xAC;
        let mut log = Log { on: lei, at: 0, history: &mut self.history };
        for c in &mut self.cloths {
            if c.bone == 15 && body.held.is_none() {
                continue;
            }
            if reset {
                c.reset(body, g, &mut log, still);
            } else {
                c.step(body, g, &mut log);
            }
        }
    }
}
