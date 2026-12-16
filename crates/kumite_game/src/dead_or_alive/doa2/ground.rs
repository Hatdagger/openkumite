//! A stage's ground: the height grid of its `sNN_dat.bin` (the pack's `stage_data/`, ok_doa2_converter's `grounds`)
//! and its walls (the edges 0x306090 / 0x307290 read).

use super::vmath::{atan2, cos16, div, sin16, tan16};
use glam::Vec2;
use serde_json::Value;

/// The ground 0x305668 / 0x3059A8 read ([650784..]: cell, base, min x / z, max x / z, rows [65079C], row length
/// [6507A0], grid [6507A8]: u16s, the low 12 bits the height in 1/1024 m, the top 4 an attribute); no grid: `flat`
/// everywhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground {
    flat: f32,
    shared_plane: bool,
    cell: f32,
    base: f32,
    min: [f32; 2],
    max: [f32; 2],
    rows: u32,
    row: u32,
    grid: Vec<u8>,
    /// stage 2: 0x305668 / 0x3059A8 take its grid as level at base + 1 (the pack's "level")
    level: bool,
    /// [6507AC] the walls' points (x, z), [6507B0] their edges
    points: Vec<[f32; 2]>,
    edges: Vec<Edge>,
}

/// A wall edge ([6507B0]: 8 bytes): its points, its angle (the way in, 0x3063A0), its kind (+6: below 8 and 0xFE not a
/// wall).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edge {
    pub a: u16,
    pub b: u16,
    pub angle: u16,
    pub kind: u8,
}

/// What a wall query found: its kind (0 none), the way to it (u16 in a u32) and the distance (0x3063A0's angle /
/// distance; 0x307290's out +0 / +4 / +8: the distance, the way, the way off the ray).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wall {
    pub kind: u32,
    pub angle: u32,
    pub dist: f32,
    pub off: u32,
}

/// The closed fighting boundary, inset by the fighter's clearance.
#[derive(Clone, Debug)]
pub struct Cage(Vec<Vec2>);

impl Cage {
    /// Slide along the nearest segment or stop at its corner. The rig has
    /// recessed panels, so a point can be behind one face and still inside.
    pub fn confine(&self, x: f32, z: f32) -> [f32; 2] {
        let p = Vec2::new(x, z);
        let mut nearest = p;
        let mut distance = f32::INFINITY;
        let mut inside = false;
        for (i, &a) in self.0.iter().enumerate() {
            let b = self.0[(i + 1) % self.0.len()];
            let edge = b - a;
            if (a.y > z) != (b.y > z) && x < a.x + (z - a.y) * edge.x / edge.y {
                inside = !inside;
            }
            let t = ((p - a).dot(edge) / edge.length_squared()).clamp(0., 1.);
            let q = a + edge * t;
            let d = p.distance_squared(q);
            if d < distance {
                nearest = q;
                distance = d;
            }
        }
        if inside {
            p.to_array()
        } else {
            nearest.to_array()
        }
    }
}

impl Ground {
    /// A host arena supplies one plane in world space for both feet and costume physics.
    pub(crate) fn plane(height: f32) -> Option<Self> {
        height.is_finite().then(|| Self { flat: height, shared_plane: true, ..Self::default() })
    }

    /// Stage 36 has eight solid edges and eight longer 0xfe guides.
    pub fn cage(&self, margin: f32) -> Option<Cage> {
        self.boundary(12, 8, margin)
    }

    /// The day and night rigs use the same 54 clockwise solid edges.
    pub fn rig(&self, margin: f32) -> Option<Cage> {
        self.boundary(11, 54, margin)
    }

    fn boundary(&self, kind: u8, n: usize, margin: f32) -> Option<Cage> {
        let walls: Vec<_> = self.edges.iter().filter(|e| e.kind == kind).collect();
        if walls.len() != n || !margin.is_finite() || margin < 0. {
            return None;
        }
        let mut points = Vec::with_capacity(n);
        let first = walls[0].a;
        let mut next = first;
        for i in 0..n {
            let e = walls.iter().find(|e| e.a == next)?;
            points.push(Vec2::from(*self.points.get(usize::from(e.a))?));
            if (e.b == first) != (i + 1 == n) {
                return None;
            }
            next = e.b;
        }
        if kind == 11 {
            points.reverse();
        }
        // Intersect the two inward-offset lines at each vertex. Both
        // layouts see every panel from the origin, even at a recess.
        let mut corners = Vec::with_capacity(n);
        for (i, &p) in points.iter().enumerate() {
            let a = (p - points[(i + n - 1) % n]).try_normalize()?.perp();
            let b = (points[(i + 1) % n] - p).try_normalize()?.perp();
            if (kind == 12 && a.perp_dot(b) <= 0.0) || -p.dot(b) <= margin {
                return None;
            }
            corners.push(p + (a + b) * (margin / (1.0 + a.dot(b))));
        }
        corners.iter().enumerate().all(|(i, p)| p.perp_dot(corners[(i + 1) % n]) > 0.).then_some(Cage(corners))
    }

    /// From a variant of the pack's `stage_data/index.json` "ground" and the stage's data file; None when not that
    /// shape.
    pub fn new(g: &Value, data: &[u8]) -> Option<Ground> {
        let f = |v: &Value| Some(v.as_f64()? as f32);
        if let Some(flat) = g.get("flat") {
            return Some(Ground { flat: f(flat)?, ..Default::default() });
        }
        let at = usize::try_from(g["grid"].as_u64()?).ok()?;
        let f32at = |o: usize| Some(f32::from_le_bytes(data.get(o..o + 4)?.try_into().ok()?));
        let u16at = |o: usize| Some(u16::from_le_bytes(data.get(o..o + 2)?.try_into().ok()?));
        let n = g["edges"].as_u64().unwrap_or(0) as usize;
        let (points, edges) = match (g["points"].as_u64(), g["edge_list"].as_u64()) {
            (Some(p), Some(e)) => {
                let (p, e) = (usize::try_from(p).ok()?, usize::try_from(e).ok()?);
                let edges = (0..n)
                    .map(|i| {
                        let o = e + 8 * i;
                        Some(Edge { a: u16at(o)?, b: u16at(o + 2)?, angle: u16at(o + 4)?, kind: *data.get(o + 6)? })
                    })
                    .collect::<Option<Vec<_>>>()?;
                let last = edges.iter().map(|e| usize::from(e.a.max(e.b))).max();
                let points = last.map_or(Some(Vec::new()), |m| (0..=m).map(|i| Some([f32at(p + 8 * i)?, f32at(p + 8 * i + 4)?])).collect())?;
                (points, edges)
            }
            _ => (Vec::new(), Vec::new()),
        };
        Some(Ground {
            points,
            edges,
            flat: 0.0,
            shared_plane: false,
            cell: f(&g["cell"])?,
            base: f(&g["base"])?,
            min: [f(&g["min"][0])?, f(&g["min"][1])?],
            max: [f(&g["max"][0])?, f(&g["max"][1])?],
            rows: u32::try_from(g["rows"].as_u64()?).ok()?,
            row: u32::try_from(g["row"].as_u64()?).ok()?,
            grid: data.get(at..)?.to_vec(),
            level: g["level"].as_bool().unwrap_or(false),
        })
    }

    /// 0x305668: the height at (`x`, `z`): the grid's four corners weighted (x the rows), + base + 1 (level: always); off the grid
    /// base + 1.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        if self.grid.is_empty() {
            return self.flat;
        }
        let ([x0, z0], [x1, z1], cell) = (self.min, self.max, self.cell);
        if self.level || x < x0 || x1 < x || z < z0 || z1 < z {
            return self.base + 1.0;
        }
        let (i, j) = (((x - x0) / cell) as i32, ((z - z0) / cell) as i32);
        let u = (x - (i as f32 * cell + x0)) / cell;
        let v = (z - (j as f32 * cell + z0)) / cell;
        let at = 2 * (i.wrapping_mul(self.row as i32) as u32).wrapping_add(j as u32) as usize;
        let h = |k: usize| {
            let a = at.wrapping_add(k);
            f32::from(u16::from_le_bytes([self.grid.get(a).copied().unwrap_or(0), self.grid.get(a.wrapping_add(1)).copied().unwrap_or(0)]) & 0xFFF)
        };
        let r = 2 * self.row as usize;
        let (iu, iv) = (1.0 - u, 1.0 - v);
        (iu * iv * h(0) + iu * v * h(2) + u * iv * h(r) + u * v * h(r + 2)) * f32::from_bits(0x3A80_0000) + self.base + 1.0
    }

    /// 0x305848: the height of the cell nearest (`x`, `z`) (no corners weighted), + base + 1; off the grid base + 1,
    /// native stages without a grid use 1 even when the walking surface differs.
    pub fn cell_height(&self, x: f32, z: f32) -> f32 {
        if self.grid.is_empty() {
            return if self.shared_plane { self.flat } else { 1.0 };
        }
        let ([x0, z0], [x1, z1], cell) = (self.min, self.max, self.cell);
        if x < x0 || x1 < x || z < z0 || z1 < z {
            return self.base + 1.0;
        }
        let (i, j) = (((x - x0) / cell + 0.5) as i32, ((z - z0) / cell + 0.5) as i32);
        let at = 2 * (i.wrapping_mul(self.row as i32) as u32).wrapping_add(j as u32) as usize;
        let h = u16::from_le_bytes([self.grid.get(at).copied().unwrap_or(0), self.grid.get(at.wrapping_add(1)).copied().unwrap_or(0)]) & 0xFFF;
        f32::from(h) * f32::from_bits(0x3A80_0000) + self.base + 1.0
    }

    /// 0x305F98: the attribute (& 7) of the cell at (`x`, `z`); off the grid or without one 0.
    pub fn attr(&self, x: f32, z: f32) -> u32 {
        let ([x0, z0], [x1, z1], cell) = (self.min, self.max, self.cell);
        if self.grid.is_empty() || x < x0 || x1 < x || z < z0 || z1 < z {
            return 0;
        }
        u32::from(self.raw(((x - x0) / cell) as i32, ((z - z0) / cell) as i32) >> 12) & 7
    }

    /// 0x30AA28: the floor's kind at (`x`, `z`) by the stage's function (0x5CE3C0): 0x30AA08 the cell's attribute;
    /// stages 1, 15, 34 (0x36FF30) and 16, 26, 35 (0x371910) the same, but 5 / 6 only up to 1.0 / 1.31 [64D99C] high.
    pub fn floor(&self, stage: u8, x: f32, z: f32) -> u32 {
        let a = self.attr(x, z);
        let top = match stage {
            1 | 15 | 34 => 1.0,
            16 | 26 | 35 => f32::from_bits(0x3FA7_AE14),
            _ => return a,
        };
        if matches!(a, 5 | 6) && top < self.height(x, z) {
            0
        } else {
            a
        }
    }

    /// 0x304C98 (stage 19's task's end, on the upper floor: [64E32D] 0, not mode 1): its three sides of fences
    /// rebuilt from which of its 24 fences stand (0x339A30: state not 2 / 3; flags 0x66E400 by 0x5C9DB8, the corners
    /// 0, 7, 0x15, 0x23, 0x2A standing from the set up 0x3049E4). Per place 1..0x29 (sides x -11.6, z -2.4, x 4.0;
    /// edges 45 + place, points 44 + place of the set up's 82 / 82): standing an edge of kind 0xC; else kind 0xE, its
    /// point moved back (x -10.4, z -3.6, x 2.8) unless the left one stands, and edges of kind 8 (0xA by a corner) bent
    /// 0.4 in to the standing neighbours, new points from 82 on. shortcut: the standing fences' boxes (gp+0x5E4, for
    /// 0x2BAA00's stage 19 case) are not kept.
    pub fn fenced(&self, standing: [bool; 24]) -> Ground {
        const MAP: [usize; 24] = [1, 2, 3, 4, 8, 9, 10, 11, 0x11, 0x12, 0x13, 0x14, 0x16, 0x17, 0x18, 0x19, 0x1F, 0x20, 0x21, 0x22, 0x26, 0x27, 0x28, 0x29];
        let k = f32::from_bits;
        let (i4, o4) = (k(0x3ECC_CCCD), k(0xBECC_CCCD));
        let mut g = self.clone();
        if g.edges.len() < 82 || g.points.len() < 82 {
            return g;
        }
        g.edges.truncate(82);
        g.points.truncate(82);
        let mut up = [false; 0x2B];
        for i in [0, 7, 0x15, 0x23, 0x2A] {
            up[i] = true;
        }
        for (i, &m) in MAP.iter().enumerate() {
            up[m] = standing[i];
        }
        let corner = |s: usize| if matches!(s, 7 | 0x15 | 0x23) { 0xA } else { 8 };
        for s in 1..0x2A {
            let (dir, t) = match s {
                1..=0xC if s != 7 => (0, s - 1),
                0x10..=0x1A if s != 0x15 => (1, s - 3),
                0x1E..=0x29 if s != 0x23 => (2, s - 5),
                _ => continue,
            };
            let (angle, line, back) = [(0x4000u16, k(0xC139_999A), k(0xC126_6666)), (0x8000, k(0xC019_999A), k(0xC066_6666)), (0xC000, 4.0, k(0x4033_3333))][dir];
            // the offsets in from the left / right neighbour
            let (left, right) = [([i4, i4], [i4, o4]), ([i4, o4], [o4, o4]), ([o4, o4], [o4, i4])][dir];
            let (p, c) = (44 + t, usize::from(dir == 1));
            let (a, b) = (p as u16, p as u16 + 1);
            if up[s] {
                g.edges[45 + t] = Edge { a, b, angle, kind: 0xC };
                g.points[p][c] = line;
                continue;
            }
            let (l, r) = (up[s - 1], up[s + 1]);
            g.points[p][c] = if l { line } else { back };
            let at = |g: &Ground, i: usize, o: [f32; 2]| [g.points[i][0] + o[0], g.points[i][1] + o[1]];
            let n = g.points.len() as u16;
            g.edges[45 + t] = match (l, r) {
                (false, false) => Edge { a, b, angle, kind: 0xE },
                (true, false) => {
                    let e = Edge { a: n, b, angle: angle.wrapping_add(0x2000), kind: 0xE };
                    g.points.push(at(&g, p, left));
                    g.edges.push(Edge { a, b: n, angle: e.angle, kind: corner(s - 1) });
                    e
                }
                (false, true) => {
                    let e = Edge { a, b: n, angle: angle.wrapping_sub(0x2000), kind: 0xE };
                    g.points.push(at(&g, p + 1, right));
                    g.edges.push(Edge { a: n, b, angle: e.angle, kind: corner(s + 1) });
                    e
                }
                (true, true) => {
                    g.points.push(at(&g, p, left));
                    g.points.push(at(&g, p + 1, right));
                    g.edges.push(Edge { a, b: n, angle: angle.wrapping_add(0x4000), kind: corner(s - 1) });
                    g.edges.push(Edge { a: n + 1, b, angle: angle.wrapping_sub(0x4000), kind: corner(s + 1) });
                    Edge { a: n, b: n + 1, angle, kind: 0xE }
                }
            };
        }
        g
    }

    /// A wall edge's two points.
    fn ends(&self, e: &Edge) -> ([f32; 2], [f32; 2]) {
        let p = |i: u16| self.points.get(usize::from(i)).copied().unwrap_or_default();
        (p(e.a), p(e.b))
    }

    /// 0x305E90: the wall at (`x`, `z`): off the grid or on a cell of attribute 8 or more the nearest wall edge's
    /// (0x306090, mode 0), else (or none) the cell's attribute & 7; none without a grid.
    pub fn wall(&self, x: f32, z: f32) -> Wall {
        if self.grid.is_empty() {
            return Wall::default();
        }
        let ([x0, z0], [x1, z1], cell) = (self.min, self.max, self.cell);
        let attr = if x < x0 || x1 < x || z < z0 || z1 < z { 8 } else { u32::from(self.raw(((x - x0) / cell) as i32, ((z - z0) / cell) as i32) >> 12) };
        if attr < 8 {
            return Wall { kind: attr, ..Wall::default() };
        }
        let w = self.nearest(x, z, 0);
        if w.kind != 0 {
            w
        } else {
            Wall { kind: attr & 7, ..w }
        }
    }

    /// Whether mode `mode` (0x306090 / 0x307290) takes edge kind `k`: 0 / 1 / 3 the walls (8.., not 0xFE), 2 those but
    /// 8, 0xA, 0xC, 0xE, 0x10, 0x14 and 0x16, with 0xFE (0x306138).
    fn takes(mode: u32, k: u8) -> bool {
        match mode {
            2 => k >= 9 && ![0xA, 0xC, 0xE, 0x10, 0x14, 0x16].contains(&k),
            _ => k >= 8 && k != 0xFE,
        }
    }

    /// 0x306090: the edge nearest (`x`, `z`) by 0x306258 (the higher kind on a tie) and its side (0x3063A0).
    pub(super) fn nearest(&self, x: f32, z: f32, mode: u32) -> Wall {
        let mut best: Option<(f32, &Edge)> = None;
        for e in self.edges.iter().filter(|e| Self::takes(mode, e.kind)) {
            let d = self.metric(x, z, e);
            best = match best {
                Some((b, be)) if !(d < b) && !(b == d && be.kind < e.kind) => Some((b, be)),
                _ => Some((d, e)),
            };
        }
        best.map_or(Wall::default(), |(_, e)| self.side(x, z, mode, e))
    }

    /// 0x306258: how near (`x`, `z`) is edge `e`: before a or past b the squared distance to that end (a hair,
    /// [64B8F8] / [64B8FC] 0.0001, by how far past), else the squared distance to the line.
    fn metric(&self, x: f32, z: f32, e: &Edge) -> f32 {
        let (a, b) = self.ends(e);
        let (dx, dz) = (x - a[0], z - a[1]);
        let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
        let t = dz * ez + dx * ex;
        if t <= 0.0 {
            return (dz * dz + dx * dx) - t * 0.0001;
        }
        let (bx, bz) = (x - b[0], z - b[1]);
        let u = bz * ez + bx * ex;
        if 0.0 <= u {
            return (bz * bz + bx * bx) + u * 0.0001;
        }
        let w = atan2(ex, ez).into();
        let d = -sin16(w) * bz + cos16(w) * bx;
        d * d
    }

    /// 0x3063A0: (`x`, `z`) against edge `e`: on its inner side (its angle's way; mode < 2 only), the way and distance
    /// to the nearest point of it (an end, or the line along its normal); modes 2 / 3 an end behind the line turns
    /// round with the distance negative.
    fn side(&self, x: f32, z: f32, mode: u32, e: &Edge) -> Wall {
        let (a, b) = self.ends(e);
        let (dx, dz, ex, ez) = (x - a[0], z - a[1], b[0] - a[0], b[1] - a[1]);
        let (mut s, mut c) = (sin16(e.angle.into()), cos16(e.angle.into()));
        if mode != 0 {
            (c, s) = (-c, -s);
        }
        let (nx, nz) = if ex * c + -ez * s < 0.0 { (ez, -ex) } else { (-ez, ex) };
        if mode < 2 && dz * nz + dx * nx <= 0.0 {
            return Wall::default();
        }
        let end = |px: f32, pz: f32| {
            let mut w = Wall { kind: e.kind.into(), angle: atan2(px, pz).into(), dist: (pz * pz + px * px).sqrt(), off: 0 };
            if mode >= 2 && pz * nz + px * nx <= 0.0 {
                (w.angle, w.dist) = (w.angle.wrapping_sub(0x8000) & 0xFFFF, -w.dist);
            }
            w
        };
        if dz * ez + dx * ex <= 0.0 {
            return end(dx, dz);
        }
        let (bx, bz) = (x - b[0], z - b[1]);
        if 0.0 <= bz * ez + bx * ex {
            return end(bx, bz);
        }
        // (from b: the game keeps b's offsets by then)
        let way: u32 = atan2(nx, nz).into();
        Wall { kind: e.kind.into(), angle: way, dist: cos16(way as i32) * bz + sin16(way as i32) * bx, off: 0 }
    }

    /// 0x307290: the wall a reach from (`x`, `z`) at way `angle` meets (`q`: the reach, the half width of its way
    /// (0x7FFF and over: any), the half width of a cone; 0x3077C0 per edge), mode 0 the nearest, 1 / 3 the one most
    /// along the way, 2 the one least off it (3: the kinds 0x2BBDC0 takes); modes below 3 only when no other edge
    /// crosses the way to it first (0x3070F8, 0.001 [64B904] short of it). shortcut: mode 3 (0x2BBDC0) not ported.
    pub fn ray(&self, q: (f32, i32, i32), x: f32, z: f32, angle: u32, mode: u32) -> Wall {
        if self.points.is_empty() || self.edges.is_empty() || q.0 <= 0.0 || q.1 < 0 || q.2 < 0 || mode >= 3 {
            return Wall::default();
        }
        let off = |w: u32| (((w.wrapping_sub(angle).wrapping_add(0x8000) & 0xFFFF) as i32 - 0x8000) as f32).abs();
        let off2 = |w: u32| ((((w.wrapping_add(0x8000)) & 0xFFFF) as i32 - 0x8000) as f32).abs();
        let mut best: Option<(Wall, &Edge)> = None;
        for e in self.edges.iter().filter(|e| Self::takes(0, e.kind)) {
            let Some(w) = self.reach(q, x, z, angle, mode, e) else { continue };
            let take = match &best {
                None => true,
                Some((b, _)) => match mode {
                    0 => w.dist < b.dist,
                    1 => off(w.angle) < off(b.angle),
                    _ => off2(w.off) < off2(b.off),
                },
            };
            if take {
                best = Some((w, e));
            }
        }
        let Some((w, be)) = best else { return Wall::default() };
        let mut near = (w.dist - 0.001, be);
        for e in self.edges.iter().filter(|e| Self::takes(0, e.kind)) {
            if let Some(d) = self.cross(x, z, w.angle, e)
                && 0.0 < d
                && d < near.0
            {
                near = (d, e);
            }
        }
        if !std::ptr::eq(near.1, be) {
            return Wall::default();
        }
        Wall { kind: be.kind.into(), angle: w.angle & 0xFFFF, ..w }
    }

    /// 0x3077C0: the nearest point of edge `e` (from its inner side, within the reach `q.0`) inside the way's half width
    /// `q.1` and the cone `q.2` from (`x`, `z`) at `angle`; mode 1 the point most along the way. None when out of reach.
    fn reach(&self, q: (f32, i32, i32), x: f32, z: f32, angle: u32, mode: u32, e: &Edge) -> Option<Wall> {
        let (a, b) = self.ends(e);
        let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
        let mut way = u32::from(atan2(ex, ez));
        let len = (ex * ex + ez * ez).sqrt();
        let (mut hi, mut lo) = (len, 0.0f32);
        if (way.wrapping_sub(e.angle.into()) & 0xFFFF) > 0x7FFF {
            (lo, way, hi) = (-len, way.wrapping_sub(0x8000) & 0xFFFF, 0.0);
        }
        let (c, s) = (cos16(way as i32), sin16(way as i32));
        let (px, pz) = (x - a[0], z - a[1]);
        let d = -s * pz + c * px;
        if d <= 0.0 || q.0 < d {
            return None;
        }
        let t = c * pz + s * px;
        let d2 = d * d;
        let h = (q.0 * q.0 - d2).sqrt();
        (hi, lo) = (hi - t, lo - t);
        if h < hi {
            hi = h;
        }
        if lo < -h {
            lo = -h;
        }
        if hi < lo {
            return None;
        }
        if q.2 < 0x4000 {
            let k = tan16(q.2) * d;
            if k < hi {
                hi = k;
            }
            if lo < -k {
                lo = -k;
            }
            if hi < lo {
                return None;
            }
        }
        // a second interval [gap.0, gap.1] when the way's width leaves a hole in the middle
        let mut gap = None;
        if q.1 <= 0x7FFF {
            let rel = angle.wrapping_sub(way) & 0xFFFF;
            let (plus, minus) = ((rel.wrapping_add(q.1 as u32)) & 0xFFFF, rel.wrapping_sub(q.1 as u32) & 0xFFFF);
            if rel > 0x8000 {
                if plus > 0x8000 {
                    let k = tan16(plus as i32 + 0x4000) * d;
                    if k < hi {
                        hi = k;
                    }
                }
                if minus > 0x8000 {
                    let k = tan16(minus as i32 + 0x4000) * d;
                    if lo < k {
                        lo = k;
                    }
                }
                if hi < lo {
                    return None;
                }
            } else {
                let (mut ka, mut kb) = (0.0, 0.0);
                let a_in = plus <= 0x8000 || {
                    ka = tan16(plus as i32 - 0x4000) * d;
                    ka < lo
                };
                let b_in = minus <= 0x8000 || {
                    kb = tan16(minus as i32 - 0x4000) * d;
                    hi < kb
                };
                match (a_in, b_in) {
                    (true, true) => return None,
                    (false, false) => gap = Some((ka, kb)),
                    (false, true) => hi = ka,
                    (true, false) => lo = kb,
                }
            }
        }
        let at = if mode == 1 {
            let rel = angle.wrapping_sub(way) & 0xFFFF;
            if rel > 0x8000 {
                let k = tan16(rel as i32 - 0x4000) * d;
                match gap {
                    Some((g0, _)) if lo <= k && k <= g0 => k,
                    Some((_, g1)) if g1 <= k && k <= hi => k,
                    Some((g0, g1)) if g0 < k && k < g1 => {
                        if k - g0 < g1 - k {
                            g0
                        } else {
                            g1
                        }
                    }
                    None if lo <= k && k <= hi => k,
                    _ if k < lo => lo,
                    _ => hi,
                }
            } else if rel < 0x4000 {
                hi
            } else {
                lo
            }
        } else if lo <= 0.0 && 0.0 <= hi {
            0.0
        } else if lo.abs() < hi.abs() {
            lo
        } else {
            hi
        };
        let off: u32 = atan2(at, d).into();
        Some(Wall { kind: e.kind.into(), dist: (d2 + at * at).sqrt(), angle: off.wrapping_add(way.wrapping_sub(0x4000)), off })
    }

    /// 0x306F48 (mode 1: 0x306EC0): the nearest edge the way at `angle` from (`x`, `z`) crosses ahead (0x3070F8), its
    /// kind and distance ((0, 0) none); mode 0 the walls (8.., not 0xFE), 1 those but 8, 0xA, 0xC, 0xE, 0x10, 0x14,
    /// 0x16 (0xFE kept), else every edge.
    pub(super) fn first_hit(&self, x: f32, z: f32, angle: u32, mode: u32) -> (u32, f32) {
        let mut best: Option<(f32, &Edge)> = None;
        for e in &self.edges {
            let take = match mode {
                0 => e.kind >= 8 && e.kind != 0xFE,
                1 => e.kind >= 9 && ![0xA, 0xC, 0xE, 0x10, 0x14, 0x16].contains(&e.kind),
                _ => true,
            };
            let Some(d) = self.cross(x, z, angle, e).filter(|&d| take && 0.0 < d) else { continue };
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, e));
            }
        }
        best.map_or((0, 0.0), |(d, e)| (e.kind.into(), d))
    }

    /// 0x3070F8: where the way at `angle` from (`x`, `z`) crosses edge `e` (its ends on both sides of it): the distance
    /// along it; None when it does not.
    fn cross(&self, x: f32, z: f32, angle: u32, e: &Edge) -> Option<f32> {
        let (a, b) = self.ends(e);
        let (ax, az, bx, bz) = (a[0] - x, a[1] - z, b[0] - x, b[1] - z);
        let (c, s) = (cos16(angle as i32), sin16(angle as i32));
        let (sa, sb) = (-s * az + c * ax, -s * bz + c * bx);
        if (0.0 <= sa) == (0.0 <= sb) {
            return None;
        }
        let (ta, tb) = (c * az + s * ax, c * bz + s * bx);
        Some(div(ta * sb - tb * sa, sb - sa))
    }

    /// The grid's raw u16 at row `i`, column `j` (past the grid's bytes 0).
    fn raw(&self, i: i32, j: i32) -> u16 {
        let a = 2 * (i.wrapping_mul(self.row as i32).wrapping_add(j) as u32) as usize;
        u16::from_le_bytes([self.grid.get(a).copied().unwrap_or(0), self.grid.get(a.wrapping_add(1)).copied().unwrap_or(0)])
    }

    /// 0x3059A8: the ground's normal at (`x`, `z`), not of unit length (y the cell): off the grid, flat or on a cell of
    /// attribute 4 (0, 1, 0); inside rows / columns 1..rows-2 / row-2 with an attribute below 8 the four corners'
    /// slopes taken over their neighbours (central differences) and weighted, else the cell's own slopes.
    pub fn normal(&self, x: f32, z: f32) -> [f32; 3] {
        let ([x0, z0], [x1, z1], cell) = (self.min, self.max, self.cell);
        if self.grid.is_empty() || self.level || x < x0 || x1 < x || z < z0 || z1 < z {
            return [0.0, 1.0, 0.0];
        }
        let (i, j) = (((x - x0) / cell) as i32, ((z - z0) / cell) as i32);
        let u = (x - (i as f32 * cell + x0)) / cell;
        let v = (z - (j as f32 * cell + z0)) / cell;
        // a corner's height: * 2^-10 + base, + 1
        let k = f32::from_bits(0x3A80_0000);
        let at = |i: i32, j: i32| f32::from(self.raw(i, j) & 0xFFF) * k + self.base + 1.0;
        let (c00, c01, c10, c11) = (at(i, j), at(i, j + 1), at(i + 1, j), at(i + 1, j + 1));
        let (iu, iv) = (1.0 - u, 1.0 - v);
        let attr = self.raw(i, j) >> 12;
        if attr == 4 {
            return [0.0, 1.0, 0.0];
        }
        if i <= 0 || i + 2 >= self.rows as i32 || j <= 0 || j + 2 >= self.row as i32 || attr >= 8 {
            return [iv * (c00 - c10) + v * (c01 - c11), cell, iu * (c00 - c01) + u * (c10 - c11)];
        }
        let h = 0.5;
        // along x: (the row before - c00 + c00 - c10) / 2 at (i, j) / (i, j + 1), (c00 - the row after + c00 - c10) / 2 at
        // (i + 1, ..)
        let (a0, a1) = (at(i - 1, j) - c00, at(i - 1, j + 1) - c01);
        let (b0, b1) = (c10 - at(i + 2, j), c11 - at(i + 2, j + 1));
        let gx = ((a0 + c00 - c10) * h * iu + (b0 + c00 - c10) * h * u) * iv + ((a1 + c01 - c11) * h * iu + (b1 + c01 - c11) * h * u) * v;
        let (p0, p1) = (at(i, j - 1) - c00, at(i + 1, j - 1) - c10);
        let (q0, q1) = (c11 - at(i + 1, j + 2), c01 - at(i, j + 2));
        let gz = ((p0 + c00 - c01) * h * iv + (q1 + c00 - c01) * h * v) * iu + ((p1 + c10 - c11) * h * iv + (q0 + c10 - c11) * h * v) * u;
        [gx, cell, gz]
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn cage_keeps_fast_steps_inside_all_eight_faces() {
        let mut g = Ground {
            points: vec![[1., 3.], [-1., 3.], [-3., 1.], [-3., -1.], [-1., -3.], [1., -3.], [3., -1.], [3., 1.]],
            edges: (0..8).map(|a| Edge { a, b: (a + 1) % 8, kind: 12, angle: 0 }).collect(),
            ..Default::default()
        };
        g.edges.reverse();
        g.edges.push(Edge { a: 0, b: 4, kind: 254, angle: 0 });
        let cage = g.cage(0.4).unwrap();
        assert_eq!(cage.confine(1., -1.), [1., -1.]);
        for x in -12..=12 {
            for z in -12..=12 {
                let [a, b] = cage.confine(x as f32, z as f32).map(f32::abs);
                assert!(a.max(b) <= 2.6001);
                assert!(a + b <= 4.0001 - 0.4 * 2f32.sqrt());
            }
        }
        g.edges[1].kind = 254;
        assert!(g.cage(0.4).is_none());
    }

    #[test]
    fn rig_follows_recesses_and_confines_every_panel() {
        let mut g = Ground {
            points: (0..54)
                .map(|i| {
                    let r = if i % 9 == 0 { 9. } else { 10. };
                    (Vec2::from_angle(-(i as f32) * std::f32::consts::TAU / 54.) * r).to_array()
                })
                .collect(),
            edges: (0..54).map(|a| Edge { a, b: (a + 1) % 54, kind: 11, angle: 0 }).collect(),
            ..Default::default()
        };
        g.edges.reverse();
        let cage = g.rig(0.45).unwrap();
        assert_eq!(cage.confine(8., 0.), [8., 0.]);
        // A recessed vertex projects sideways onto the nearer panel.
        let q = Vec2::from(cage.confine(9., 0.));
        assert!((q.distance(Vec2::new(9., 0.)) - 0.45).abs() < 1e-5);
        for (i, &a) in cage.0.iter().enumerate() {
            let b = cage.0[(i + 1) % 54];
            let mid = a.midpoint(b);
            let outward = (a - b).normalize().perp();
            let inner = mid - outward * 0.1;
            assert_eq!(cage.confine(inner.x, inner.y), inner.to_array());
            let outer = mid + outward * 0.1;
            let q = Vec2::from(cage.confine(outer.x, outer.y));
            assert!(q.distance(mid) < 1e-5);
            assert!(q.distance(Vec2::from(cage.confine(q.x, q.y))) < 1e-5);
        }
        g.edges[1].b = g.edges[1].a;
        assert!(g.rig(0.45).is_none());
    }

    #[test]
    #[ignore = "needs the DOA2 Hardcore pack's assets directory in OK_DOA2_ASSETS"]
    fn both_rigs_keep_clearance_against_the_exported_walls() {
        let root = std::path::PathBuf::from(std::env::var_os("OK_DOA2_ASSETS").unwrap()).join("stage_data");
        let index: Value = serde_json::from_slice(&std::fs::read(root.join("index.json")).unwrap()).unwrap();
        for stage in [38, 44] {
            let data = std::fs::read(root.join(format!("s{stage}_dat.bin"))).unwrap();
            let ground = Ground::new(&index[format!("stage{stage}")]["ground"][0], &data).unwrap();
            let rig = ground.rig(0.45).unwrap();
            assert_eq!(rig.0.len(), 54);
            for edge in ground.edges.iter().filter(|e| e.kind == 11) {
                let (a, b) = ground.ends(edge);
                let (a, b) = (Vec2::from(a), Vec2::from(b));
                let out = (b - a).normalize().perp();
                let mid = a.midpoint(b);
                let p = mid + out * 0.2;
                let q = Vec2::from(rig.confine(p.x, p.y));
                assert!((mid - out * 0.45).distance(q) < 1e-4);
                assert!(ground.height(q.x, q.y) > ground.height(0., 0.));
            }
        }
    }

    #[test]
    fn the_ground_weighs_its_grid_and_is_flat_off_it() {
        // a 2 x 2 grid: heights 0, 1024, 2048, 0 (bit 15 set: not height)
        let data = [0u16, 1024, 2048, 0x8000].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let g = Ground::new(&serde_json::json!({"cell": 1.0, "base": 0.5, "min": [0.0, 0.0], "max": [1.0, 1.0], "rows": 2, "row": 2, "grid": 0}), &data).unwrap();
        assert_eq!(g.height(0.0, 0.0), 1.5);
        assert_eq!(g.height(0.0, 0.5), 2.0);
        assert_eq!(g.height(0.5, 0.5), 2.25);
        assert_eq!(g.height(-1.0, 0.0), 1.5);
        // past the grid's bytes reads 0
        assert_eq!(g.height(1.0, 1.0), 1.5);
        let flat = Ground::new(&serde_json::json!({"flat": 1.95}), &[]).unwrap();
        assert_eq!(flat.height(3.0, 4.0), 1.95_f32);
        assert_eq!(flat.cell_height(3.0, 4.0), 1.0);
        assert!(Ground::new(&serde_json::json!({"cell": 1.0}), &data).is_none());
        // at the grid's edge the cell's own slopes (the corners 1.5, 2.5, 3.5, 1.5); flat and off the grid straight up
        assert_eq!(g.normal(0.0, 0.0), [-2.0, 1.0, -1.0]);
        assert_eq!((flat.normal(3.0, 4.0), g.normal(-1.0, 0.0)), ([0.0, 1.0, 0.0], [0.0, 1.0, 0.0]));
    }

    #[test]
    fn a_wall_is_found_from_its_inner_side_and_along_a_way() {
        // a 1 x 1 grid at the origin, one wall (kind 8, way in 0) from (-1, 1) to (1, 1)
        let mut data = vec![0u8; 2];
        data.extend([-1.0f32, 1.0, 1.0, 1.0].iter().flat_map(|v| v.to_le_bytes()));
        data.extend([0u16, 1, 0].iter().flat_map(|v| v.to_le_bytes()).chain([8, 0]));
        let j = serde_json::json!({"cell": 0.1, "base": 0.0, "min": [0.0, 0.0], "max": [0.1, 0.1], "rows": 1, "row": 1, "grid": 0,
            "edges": 1, "points": 2, "edge_list": 18});
        let g = Ground::new(&j, &data).unwrap();
        assert_eq!(g.wall(0.0, 1.5), Wall { kind: 8, angle: 0, dist: 0.5, off: 0 });
        // on the grid its attribute; off it but behind the wall none
        assert_eq!((g.wall(0.05, 0.05).kind, g.wall(0.0, 0.5).kind), (0, 0));
        assert_eq!(g.ray((1.0, 0x2000, 0), 0.0, 0.5, 0, 1), Wall { kind: 8, angle: 0, dist: 0.5, off: 0 });
        // out of reach, or the way turned off it
        assert_eq!((g.ray((0.4, 0x2000, 0), 0.0, 0.5, 0, 1).kind, g.ray((1.0, 0x2000, 0), 0.0, 0.5, 0x8000, 1).kind), (0, 0));
    }
}
