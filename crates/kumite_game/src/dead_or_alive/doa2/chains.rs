//! A costume's chains (its hair, cords, sashes): the `.dat` type 1 physics records (ok_doa2_converter's
//! `models/char/<id>.chains.json`), moved each frame as SLUS_200.71's 0x22BF00 does (0x22BCD0 when the physics is
//! reset: a round's start, a replay's) and placed for drawing as 0x22CC38 (a chunk per node) / 0x22D0C0 (one chunk
//! the nodes move) do. Only drawing reads them: they never feed the fight's rules.

use super::ground::Ground;
use super::vmath::{cross, div, normalize, Mat};
use serde_json::Value;

/// A collision shape (+0x54's 0x1C-byte records): the bone whose space it is in, its kind (0 a box, 1 a box rounded
/// by half its depth, 2 a capsule along axis p0, 3 a sphere, 4 an ellipsoid) and its numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub bone: usize,
    pub kind: u8,
    pub p: [f32; 6],
}

/// A chain record (0x22BB40 copies it into the player's chain state, 0x80 bytes at 0x447540 + 0x5D00 p).
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    /// +0 the nodes, +1 the bone it hangs from, +2 the draw mode (0: not moved)
    pub nodes: usize,
    pub bone: usize,
    pub mode: u8,
    /// +4 a segment's length, +8 the fall per frame, +0xC how much of its last place a node keeps, +0x10 the damping,
    /// +0x40 the pull's decay per node, +0x44 the stiffness, +0x48 the wind's scale, +0x4C the cap of a node's move
    pub seg: f32,
    pub gravity: f32,
    pub inertia: f32,
    pub damping: f32,
    pub decay: f32,
    pub stiffness: f32,
    pub wind: f32,
    pub cap: f32,
    /// +0x20 the attach point, +0x30 the pull (both in the bone's space)
    pub attach: [f32; 3],
    pub pull: [f32; 3],
    pub shapes: Vec<Shape>,
    /// one chunk whose vertices the nodes move (0x22D0C0), drawn at the attach point (`anchored`, 0xFFFF) or by its own
    /// list (0xFFFE); else a chunk per node (0x22CC38)
    pub deform: bool,
    pub anchored: bool,
    /// the costume glb's node of the first node's joint (the others follow)
    pub joint: usize,
}

/// A node (0x40 bytes at the state's +0x54): its start, its segment, its last pull and its last move (w as the VU
/// leaves it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Node {
    pub pos: [f32; 4],
    pub seg: [f32; 4],
    pub vel: [f32; 4],
    pub last: [f32; 4],
}

/// A costume's chains and their nodes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chains {
    pub chains: Vec<Chain>,
    pub nodes: Vec<Vec<Node>>,
}

/// 0x379678: `v`'s x, y, z scaled to length `r` (w kept).
pub(super) fn resize(v: [f32; 4], r: f32) -> [f32; 4] {
    let n = normalize(v);
    [n[0] * r, n[1] * r, n[2] * r, v[3]]
}

pub(super) fn add3(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3]]
}

pub(super) fn sub3(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3]]
}

pub(super) fn xyz(v: [f32; 4]) -> [f32; 3] {
    [v[0], v[1], v[2]]
}

/// The pushes out of a shape (0x22C4B0 / 0x22C618 / 0x22C788 / 0x22C8B8 / 0x22C968) of a point `l` in its bone's
/// space; whether it moved.
fn push(l: &mut [f32; 4], s: &Shape) -> bool {
    let p = s.p;
    // (a push away from a centre by `d` to radius `r`: d's length; at the centre by d itself)
    let away = |d: [f32; 3], r: f32| -> Option<f32> {
        let dist = ((d[0] * d[0] + d[1] * d[1]) + d[2] * d[2]).abs().sqrt();
        (dist < r).then(|| if dist == 0.0 { 1.0 } else { div(r - dist, dist) })
    };
    match s.kind {
        0 => {
            let d = [l[0] - p[0], p[1] - l[0], l[1] - p[2], p[3] - l[1], l[2] - p[4], p[5] - l[2]];
            if d.iter().any(|&x| x < 0.0) {
                return false;
            }
            let (mut at, mut m) = (0, d[0]);
            for (i, &x) in d.iter().enumerate().skip(1) {
                if x < m {
                    (at, m) = (i, x);
                }
            }
            match at {
                0 => l[0] -= m,
                1 => l[0] += m,
                2 => l[1] -= m,
                3 => l[1] += m,
                4 => l[2] -= m,
                _ => l[2] += m,
            }
            true
        }
        1 => {
            let (x, y, z) = (l[0], l[1], l[2]);
            if !(x < p[1] && p[0] < x && y < p[3] && p[2] < y && z < p[5] && p[4] < z) {
                return false;
            }
            let r = (p[5] - p[4]) * 0.5;
            let side = |v: f32, lo: f32, hi: f32| {
                if hi - r < v {
                    v - (hi - r)
                } else if v < lo + r {
                    v - (lo + r)
                } else {
                    0.0
                }
            };
            let d = [side(x, p[0], p[1]), side(y, p[2], p[3]), z - (p[4] + r)];
            let Some(k) = away(d, r) else { return false };
            l[2] = z + k * d[2];
            l[0] = x + k * d[0];
            l[1] = y + k * d[1];
            true
        }
        2 => {
            // the axis p0 (x 0, y 1, else z) and the other two
            let (a, b, c) = match p[0] as i32 {
                0 => (2, 1, 0),
                1 => (0, 2, 1),
                _ => (0, 1, 2),
            };
            let (da, db) = (l[a] - p[1], l[b] - p[2]);
            let dc = if p[5] < l[c] {
                l[c] - p[5]
            } else if l[c] < p[4] {
                l[c] - p[4]
            } else {
                0.0
            };
            let Some(k) = away([da, db, dc], p[3]) else { return false };
            l[a] += k * da;
            l[b] += k * db;
            l[c] += k * dc;
            true
        }
        3 => {
            let d = [l[0] - p[0], l[1] - p[1], l[2] - p[2]];
            let Some(k) = away(d, p[3]) else { return false };
            l[2] += k * d[2];
            l[0] += k * d[0];
            l[1] += k * d[1];
            true
        }
        _ => {
            let n = [div(l[0] - p[0], p[3]), div(l[1] - p[1], p[4]), div(l[2] - p[2], p[5])];
            let Some(k) = away(n, 1.0) else { return false };
            l[2] += k * n[2] * p[5];
            l[0] += k * n[0] * p[3];
            l[1] += k * n[1] * p[4];
            true
        }
    }
}

/// 0x22C2D0: the segment `d` from `p` with its end pushed out of the shapes (each in its bone's space: `inv` the
/// bones' inverses), then scaled back to length `seg`.
pub(super) fn collide(shapes: &[Shape], bones: &[Mat; 23], inv: &[Mat], p: [f32; 4], d: &mut [f32; 4], seg: f32) {
    let mut e = [p[0] + d[0], p[1] + d[1], p[2] + d[2], d[3]];
    let mut moved = false;
    for s in shapes {
        let (Some(i), Some(m)) = (inv.get(s.bone), bones.get(s.bone)) else { continue };
        let mut l = i.apply(xyz(e), 1.0);
        if push(&mut l, s) {
            e = m.apply(xyz(l), 1.0);
            moved = true;
        }
    }
    if moved {
        let v = sub3(e, p);
        *d = resize(v, seg);
        d[3] = v[3];
    }
}

/// 0x22BA40: a segment `d` from height `y` whose end is under the floor: laid along it (its end on the floor), or
/// straight up from a start under it by more than `seg`.
pub(super) fn floor(d: &mut [f32; 4], y: f32, floor: f32, seg: f32) {
    if !(y + d[1] < floor) {
        return;
    }
    let h = floor - y;
    if y < floor && seg < h {
        (d[0], d[1], d[2]) = (0.0, seg, 0.0);
        return;
    }
    d[1] = 0.0;
    if d[0] == 0.0 && d[2] == 0.0 {
        d[0] = 1.0;
    }
    *d = resize(*d, (seg * seg - h * h).abs().sqrt());
    d[1] = h;
}

impl Chains {
    /// A costume's `chains.json` (none, or not that shape: no chains).
    pub fn from_json(v: &Value) -> Chains {
        let f = |v: &Value| v.as_f64().map(|x| x as f32);
        let f3 = |v: &Value| Some([f(&v[0])?, f(&v[1])?, f(&v[2])?]);
        let chain = |c: &Value| -> Option<Chain> {
            let shapes = c["shapes"].as_array()?.iter().map(|s| {
                let p: Vec<f32> = s["p"].as_array()?.iter().map(f).collect::<Option<_>>()?;
                Some(Shape { bone: usize::try_from(s["bone"].as_u64()?).ok()?, kind: u8::try_from(s["kind"].as_u64()?).ok()?, p: p.try_into().ok()? })
            });
            Some(Chain {
                nodes: usize::try_from(c["nodes"].as_u64()?).ok()?,
                bone: usize::try_from(c["bone"].as_u64()?).ok().filter(|&b| b < 23)?,
                mode: u8::try_from(c["mode"].as_u64()?).ok()?,
                seg: f(&c["seg"])?,
                gravity: f(&c["gravity"])?,
                inertia: f(&c["inertia"])?,
                damping: f(&c["damping"])?,
                decay: f(&c["decay"])?,
                stiffness: f(&c["stiffness"])?,
                wind: f(&c["wind"])?,
                cap: f(&c["cap"])?,
                attach: f3(&c["attach"])?,
                pull: f3(&c["pull"])?,
                shapes: shapes.collect::<Option<_>>()?,
                deform: c["deform"].as_bool()?,
                anchored: c["anchored"].as_bool()?,
                joint: usize::try_from(c["joint"].as_u64()?).ok()?,
            })
        };
        let chains: Vec<Chain> = v.as_array().map(|a| a.iter().filter_map(chain).collect()).unwrap_or_default();
        let nodes = chains.iter().map(|c| vec![Node::default(); c.nodes]).collect();
        Chains { chains, nodes }
    }

    /// The nodes as the game's RAM holds them (0x4491D0 + 0x5D00 p: 0x40 bytes a node, pos, seg, vel, last), false
    /// (kept) when `b` is not that many.
    pub fn put(&mut self, b: &[u8]) -> bool {
        if b.len() != 64 * self.nodes.iter().map(Vec::len).sum::<usize>() {
            return false;
        }
        let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let v = |o: usize| [f(o), f(o + 4), f(o + 8), f(o + 12)];
        for (i, n) in self.nodes.iter_mut().flatten().enumerate() {
            *n = Node { pos: v(64 * i), seg: v(64 * i + 16), vel: v(64 * i + 32), last: v(64 * i + 48) };
        }
        true
    }

    /// 0x22BCD0 for every chain: hanging along its pull from its attach point (`bones` the body's 23 bone matrices,
    /// `inv` the inverses of bones 0..14 (0x235548)).
    pub fn reset(&mut self, bones: &[Mat; 23], inv: &[Mat], g: &Ground) {
        for (c, nodes) in self.chains.iter().zip(&mut self.nodes) {
            let m = bones[c.bone];
            let mut a = m.apply(c.attach, 1.0);
            let mut pull = m.apply(c.pull, 0.0);
            let fl = g.cell_height(a[0], a[2]) + f32::from_bits(0x3B44_9BA6);
            for n in nodes.iter_mut() {
                let mut d = resize([pull[0], pull[1] - c.gravity, pull[2], 0.0], c.seg);
                pull = pull.map(|x| x * c.decay);
                collide(&c.shapes, bones, inv, a, &mut d, c.seg);
                floor(&mut d, a[1], fl, c.seg);
                (n.seg[0], n.seg[1], n.seg[2]) = (d[0], d[1], d[2]);
                (n.pos[0], n.pos[1], n.pos[2]) = (a[0], a[1], a[2]);
                a = add3(a, d);
                (n.vel[0], n.vel[1], n.vel[2]) = (0.0, 0.0, 0.0);
                (n.last[0], n.last[1], n.last[2]) = (0.0, 0.0, 0.0);
            }
        }
    }

    /// 0x22BF00 for every chain of mode 1 and up: each node keeps part of its last place, falls, takes the wind, is
    /// damped, pulled and stiffened toward the segment before (the first toward the pull), kept out of the shapes and
    /// above the floor, at its length.
    // shortcut: the wind (0x30C800: a blast's push 0x30C9D0, and the stage's sway ring 0x5E18D0 inside the boxes
    // 0x5E57D8 at the ring's edges, test 0x3176E8; stage 9 has them) is taken as none, as in the stages without one; +0x50 (an attach point read from a vertex, 15 records) and the pause [64E452] are not
    // ported; upgrade: port them with a trace of a windy stage
    pub fn step(&mut self, bones: &[Mat; 23], inv: &[Mat], g: &Ground) {
        let wind = [0.0f32; 4];
        for (c, nodes) in self.chains.iter().zip(&mut self.nodes) {
            if c.nodes == 0 || c.mode == 0 {
                continue;
            }
            let m = bones[c.bone];
            let mut p = m.apply(c.attach, 1.0);
            let w = wind.map(|x| x * c.wind);
            let mut pull = m.apply(c.pull, 0.0);
            let fl = g.cell_height(p[0], p[2]) + f32::from_bits(0x3B44_9BA6);
            for k in 0..nodes.len() {
                let before = if k == 0 { pull } else { nodes[k - 1].seg };
                let n = &mut nodes[k];
                let mut v = sub3(n.pos, p).map(|x| x * c.inertia);
                v[3] = (n.pos[3] - p[3]) * c.inertia;
                let l = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).abs().sqrt();
                if c.cap < l {
                    let s = div(c.cap, l);
                    (v[0], v[1], v[2]) = (v[0] * s, v[1] * s, v[2] * s);
                }
                v[1] -= c.gravity;
                v = add3(v, w);
                let a = sub3(add3(v, n.vel), n.last);
                let a = [a[0] * c.damping, a[1] * c.damping, a[2] * c.damping, n.vel[3]];
                n.last = v;
                n.vel = a;
                let s = add3(add3(add3(n.seg, a), pull), v);
                let t = sub3(before, n.seg);
                let mut d = [t[0] * c.stiffness + s[0], t[1] * c.stiffness + s[1], t[2] * c.stiffness + s[2], s[3]];
                d = resize(d, c.seg);
                pull = [pull[0] * c.decay, pull[1] * c.decay, pull[2] * c.decay, pull[3]];
                collide(&c.shapes, bones, inv, p, &mut d, c.seg);
                floor(&mut d, p[1], fl, c.seg);
                n.pos = p;
                n.seg = d;
                p = add3(p, d);
            }
        }
    }

    /// Where each chain node's joint is drawn (the costume glb's node, its world matrix): 0x22D0C0's frames at each
    /// node's end (the moved chunk's vertices are in them), 0x22CC38's frame of each node's chunk.
    // shortcut: mode 3 (0x22CF58: turned by 0x28D5E0's float atan2s; 18 records, forearms) is drawn as mode 1;
    // upgrade: port 0x28D5E0
    pub fn joints(&self, bones: &[Mat; 23], inv: &[Mat]) -> Vec<(usize, Mat)> {
        let mut out = Vec::new();
        for (c, nodes) in self.chains.iter().zip(&self.nodes) {
            let (Some(m), Some(i)) = (bones.get(c.bone), inv.get(c.bone)) else { continue };
            // the segments in the bone's space
            let t: Vec<[f32; 4]> = nodes.iter().map(|n| i.apply(xyz(n.seg), 0.0)).collect();
            // rows: y against the segment, z across it in the bone's y-z plane, x their cross
            let turn = |d: [f32; 4]| {
                let y = normalize([-d[0], -d[1], -d[2], 0.0]);
                let z = normalize([0.0, d[2], -d[1], 0.0]);
                [cross(y, z), y, z]
            };
            let anchor = {
                let mut a = *m;
                a.translate(c.attach);
                a
            };
            if c.deform {
                let mut base = if c.anchored { [0.0; 4] } else { [c.attach[0], c.attach[1], c.attach[2], 1.0] };
                for (k, &tk) in t.iter().enumerate() {
                    base = add3(base, tk);
                    let mid = t.get(k + 1).map_or(tk, |&u| add3(tk, u));
                    let [x, y, z] = turn(mid);
                    let f = Mat([x, y, z, [base[0], base[1], base[2], 1.0]]);
                    out.push((c.joint + k, f.mul(if c.anchored { &anchor } else { m })));
                }
            } else {
                let mut at = anchor.0[3];
                for (k, &tk) in t.iter().enumerate() {
                    let rows = if c.mode == 1 || c.mode == 3 {
                        let [x, y, z] = turn(tk);
                        let r = Mat([x, y, z, [0.0, 0.0, 0.0, 1.0]]).mul(&Mat([m.0[0], m.0[1], m.0[2], [0.0, 0.0, 0.0, 1.0]]));
                        [r.0[0], r.0[1], r.0[2]]
                    } else {
                        [m.0[0], m.0[1], m.0[2]]
                    };
                    let mut f = Mat([rows[0], rows[1], rows[2], at]);
                    out.push((c.joint + k, f));
                    f.translate([0.0, -c.seg, 0.0]);
                    at = f.0[3];
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(shapes: Vec<Shape>) -> Chain {
        Chain {
            nodes: 3,
            bone: 2,
            mode: 1,
            seg: 0.1,
            gravity: 0.01,
            inertia: 1.0,
            damping: 0.3,
            decay: 0.6,
            stiffness: 0.0,
            wind: 1.0,
            cap: 0.05,
            attach: [0.0, 0.0, 0.0],
            pull: [0.0, -0.01, 0.0],
            shapes,
            deform: false,
            anchored: false,
            joint: 23,
        }
    }

    #[test]
    fn a_chain_hangs_down_at_its_length_and_lies_on_the_floor() {
        let mut bones = [Mat::IDENTITY; 23];
        bones[2].0[3] = [0.0, 1.5, 0.0, 1.0];
        let inv: Vec<Mat> = bones.iter().take(15).map(Mat::rigid_inverse).collect();
        assert_eq!(inv[2].0[3], [0.0, -1.5, 0.0, 1.0]);
        let mut c = Chains { chains: vec![chain(Vec::new())], nodes: vec![vec![Node::default(); 3]] };
        c.reset(&bones, &inv, &Ground::default());
        for _ in 0..100 {
            c.step(&bones, &inv, &Ground::default());
        }
        for n in &c.nodes[0] {
            assert!(n.seg[0].abs() < 1e-6 && (n.seg[1] + 0.1).abs() < 1e-6 && n.seg[2].abs() < 1e-6, "{n:?}");
        }
        // the bone at the floor's height: the chain lies along the floor (y 1)
        bones[2].0[3] = [0.0, 1.02, 0.0, 1.0];
        let inv: Vec<Mat> = bones.iter().take(15).map(Mat::rigid_inverse).collect();
        for _ in 0..50 {
            c.step(&bones, &inv, &Ground::default());
        }
        let last = c.nodes[0][2];
        assert!((last.pos[1] + last.seg[1] - 1.003).abs() < 1e-4, "{last:?}");
        assert_eq!(c.joints(&bones, &inv).len(), 3);
    }

    #[test]
    fn the_shapes_push_a_point_out() {
        let mut l = [0.05, 0.0, 0.0, 1.0];
        assert!(push(&mut l, &Shape { bone: 0, kind: 0, p: [-0.1, 0.1, -0.2, 0.2, -0.2, 0.2] }));
        assert_eq!(l[0], 0.1);
        let mut l = [0.0, 0.02, 0.0, 1.0];
        assert!(push(&mut l, &Shape { bone: 0, kind: 3, p: [0.0, 0.0, 0.0, 0.1, 0.0, 0.0] }));
        assert!((l[1] - 0.1).abs() < 1e-6);
        let mut l = [0.0, 0.5, 0.03, 1.0];
        assert!(push(&mut l, &Shape { bone: 0, kind: 2, p: [1.0, 0.0, 0.0, 0.05, 0.0, 1.0] }));
        assert!((l[2] - 0.05).abs() < 1e-6 && l[1] == 0.5);
        assert!(!push(&mut [1.0, 1.0, 1.0, 1.0], &Shape { bone: 0, kind: 4, p: [0.0, 0.0, 0.0, 0.1, 0.2, 0.3] }));
    }
}
