//! The push between the fighters (SLUS_200.71 0x2A1188, the motion task's after the positions 0x299410): while their
//! push shapes touch (0x292A40) each one's step toward the other is shared out by weight, and both are pushed apart a
//! little more each frame they keep touching. Read op by op from the executable (doa2core RE.md "Session 14").

use super::Ac;
use crate::dead_or_alive::doa2::skeleton::{touch_capsule, touch_sphere};
use crate::dead_or_alive::doa2::vmath::{atan2, cos16, sin16, Mat};

/// 0x5325F8: per character its weight class (0x2A1188's push scale row / column)
const CLASSES: [u8; 25] = [1, 1, 1, 1, 1, 0, 1, 1, 2, 2, 1, 2, 0, 0, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 2];
/// 0x532618: the share of a step into the foe that is kept, by the stepper's class (row) and the foe's (column)
const SCALES: [[f32; 3]; 3] = [[0.26, 0.24, 0.22], [0.28, 0.26, 0.24], [0.3, 0.28, 0.26]];

/// A push shape (0x48B5E0 + 8p: kind 1 a sphere, 3 a capsule): its points (a sphere's centre in [0]) and radius.
type Shape = (u8, [[f32; 4]; 2], f32);

impl Ac<'_> {
    /// 0x2A1188: the push. Keeps the positions (0x531C30), clears +0x3F; with both +0x53 and neither +0x4C 1, when
    /// the push shapes touch (+0x3F 1 both) and 0x2A2078 allows it, moves both.
    pub(in crate::dead_or_alive::doa2) fn push(&mut self) {
        for s in &mut self.f.sides {
            (s.kept, s.b3f) = (s.pos, 0);
        }
        let [a, b] = self.f.sides;
        if a.b53 == 0 || b.b53 == 0 || a.b4c == 1 || b.b4c == 1 {
            return;
        }
        self.f.e314 = self.f.f508;
        let touch = self.touching();
        // [64B4E4]
        self.f.e314 = if touch { 1.0 } else { 0.8 };
        for s in &mut self.f.sides {
            s.b3f = u8::from(touch);
        }
        if !touch || self.no_push() {
            self.f.f500 = [0.0; 2];
            for s in &mut self.f.sides {
                s.moved = [0.0; 2];
            }
        } else {
            self.apart();
        }
        (self.f.f508, self.f.e314) = (self.f.e314, 1.0);
    }

    /// 0x2A1188's push itself: each one's step since its place (0x531B80) split along its way to the foe (the facing
    /// way 0x2BE8D8 turned a quarter, toward the foe, in states 2 / 3 / 5 / 0xE / 0x10): a step into the foe is scaled
    /// by the classes (not under tests 0x15 / 0x14, nor in 2 / 3 / 0xE unless the foe is in 7) and handed on to it;
    /// [64F500 + 4p] grows by 0.0003 / distance ([64F510], at most 0.005 [64B4E8]) and pushes back along the way;
    /// the one of lower weight (`weight`) takes the other's share, the same weight both.
    fn apart(&mut self) {
        let sides = self.f.sides;
        let mut d = [[0.0f32; 2]; 2];
        for (p, s) in sides.iter().enumerate() {
            d[p] = [s.pos[0] - s.place[0][0], s.pos[2] - s.place[0][2]];
            self.me(p).moved = [-s.pos[0], -s.pos[2]];
        }
        let (pa, pb) = (sides[0].place[0], sides[1].place[0]);
        let to = u32::from(atan2(pb[0] - pa[0], pb[2] - pa[2]));
        let to = [to, to.wrapping_add(0x8000)];
        let mut way = to;
        for p in 0..2 {
            if matches!(sides[p].state, 2 | 3 | 5 | 0xE | 0x10) {
                let y = self.yaw(p).wrapping_add(0x4000);
                way[p] = if (y.wrapping_sub(to[p]).wrapping_add(0x4000) & 0xFFFF) > 0x8000 { y.wrapping_add(0x8000) } else { y };
            }
        }
        let (mut own, mut given) = ([[0.0f32; 2]; 2], [[0.0f32; 2]; 2]);
        for p in 0..2 {
            let (me, foe) = (sides[p], sides[p ^ 1]);
            let (c, s) = (cos16(way[p] as i32), sin16(way[p] as i32));
            let n = -s;
            let [dx, dz] = d[p];
            let mut along = c * dz + s * dx;
            let aside = n * dz + c * dx;
            if 0.0 < along {
                if !(self.test(p, 0x15) || self.test(p, 0x14)) && (foe.state == 7 || !matches!(me.state, 2 | 3 | 0xE)) {
                    let class = |chr: u8| usize::from(CLASSES.get(usize::from(chr)).copied().unwrap_or(0));
                    along *= SCALES[class(me.chr)][class(foe.chr)];
                }
                let (x, z) = (s * along, c * along);
                own[p] = [own[p][0] + x, own[p][1] + z];
                given[p ^ 1] = [given[p ^ 1][0] + x, given[p ^ 1][1] + z];
            } else {
                own[p] = [own[p][0] + s * along, own[p][1] + c * along];
            }
            own[p] = [own[p][0] + c * aside, own[p][1] + n * aside];
        }
        let (a, b) = (sides[0].pos, sides[1].pos);
        let (dz, dx) = (b[2] - a[2], b[0] - a[0]);
        let mut k = 0.0003 / (dx * dx + dz * dz).sqrt();
        if 0.005 < k {
            k = 0.005;
        }
        let f500 = &mut self.f.f500;
        *f500 = [f500[0] + k, f500[1] + k];
        for p in 0..2 {
            let e = self.f.f500[p];
            if 0.0 < e {
                let g = &mut given[p];
                g[0] -= sin16(way[p] as i32) * e;
                g[1] -= cos16(way[p] as i32) * e;
            } else {
                self.f.f500[p] = 0.0;
            }
        }
        let weight = [0, 1].map(|p| self.weight(p));
        for p in 0..2 {
            let q = p ^ 1;
            let mut o = own[p];
            if weight[p] <= weight[q] {
                o = [o[0] + given[p][0], o[1] + given[p][1]];
                if weight[p] < weight[q] {
                    o = [o[0] - given[q][0], o[1] - given[q][1]];
                }
            }
            let s = self.me(p);
            s.pos[0] = s.place[0][0] + o[0];
            s.pos[2] = s.place[0][2] + o[1];
            s.moved = [s.moved[0] + s.pos[0], s.moved[1] + s.pos[2]];
        }
    }

    /// 0x2A1188's weights: 3 under tests 0x15 / 0x14, 2 with +0x4B 1, 1 in 2 / 3 / 0xE unless 0x2A00B8 or in 7, -1 with
    /// +0x4B 3, else 0.
    fn weight(&self, p: usize) -> i32 {
        let s = self.s(p);
        if self.test(p, 0x15) || self.test(p, 0x14) {
            3
        } else if s.b4b == 1 {
            2
        } else if (matches!(s.state, 2 | 3 | 0xE) && !self.held_back(p)) || s.state == 7 {
            1
        } else if s.b4b == 3 {
            -1
        } else {
            0
        }
    }

    /// 0x2A2078: no push this frame: either player in a step (2 / 3) with +0x4E 0 and +0x39 1, in 4 / 6 on a foe in
    /// 0xA / 0xB, in 0xE on a downed foe (0xC) with 0x2A00B8, with [64FC90], the foe getting up (0x2C1658), the foe in
    /// 9 with +0x4B 3 under test 1, on 0xC3 in 0xD with [64FAC0] 1, or on 0x33 in 1.
    fn no_push(&self) -> bool {
        (0..2).any(|p| {
            let (s, foe) = (self.s(p), self.s(p ^ 1));
            (matches!(s.state, 2 | 3) && s.b4e == 0 && s.b39 == 1)
                || (matches!(s.state, 4 | 6) && matches!(foe.state, 0xA | 0xB))
                || (s.state == 0xE && foe.state == 0xC && self.held_back(p))
                || s.fc90 == 1
                || self.foe_rising(p)
                || (foe.state == 9 && foe.b4b == 3 && self.test(p, 1))
                || (s.state == 0xD && s.action == 0xC3 && s.fac0 == 1)
                || (s.state == 1 && s.action == 0x33)
        })
    }

    /// 0x2A00B8: with +0x4C 1 and [64F468] 3; in 1 on 0x30..0x38 or 2 on 0x96..0x99 with +0x42 1 / 2 and [64F468] 1;
    /// in 9 on a falling hit (0x2C3748) with +0x46 2 / 3; in 0xE with +0x42 1 / 2 and [64F468] 2.
    pub(super) fn held_back(&self, p: usize) -> bool {
        let s = self.s(p);
        if s.b4c == 1 && s.f468 == 3 {
            return true;
        }
        let low = s.b42.wrapping_sub(1) < 2;
        match s.state {
            1 if (0x30..0x39).contains(&s.action) => low && s.f468 == 1,
            2 if (0x96..0x9A).contains(&s.action) => low && s.f468 == 1,
            9 => self.record16_now(p)[0xC] != 0xFF && s.b46.wrapping_sub(2) < 2,
            0xE => low && s.f468 == 2,
            _ => false,
        }
    }

    /// 0x292A40: whether the push shapes touch (0x2926C8 puts each player's four, 0x292810): a sphere of player 0's
    /// against the foe's spheres (0x278C28) and capsules (0x278D38), a capsule against its spheres (0x278D38) and its
    /// capsules (0x292C90). shortcut: 0x292C90's overlap [64F0C4] is not kept (nothing reads it).
    fn touching(&self) -> bool {
        let [a, b] = [0, 1].map(|p| self.push_shapes(p));
        a.iter().any(|&(k, x, r)| {
            b.iter().any(|&(l, y, q)| match (k, l) {
                (1, 1) => touch_sphere(x[0], y[0], r + q),
                (1, 3) => touch_capsule(y, x[0], q + r),
                (3, 1) => touch_capsule(x, y[0], r + q),
                (3, 3) => {
                    // 0x292C90: the two capsules' heights overlap, then their first ends within the radii (x, z)
                    let mid = (((x[0][1] + x[1][1]) - (y[0][1] + y[1][1])) * 0.5).abs();
                    let (h, g) = ((x[0][1] - x[1][1]).abs(), y[0][1] - y[1][1]);
                    let reach = (if 0.0 < g { h + g } else { h - g }) * 0.5;
                    let (dx, dz) = (x[0][0] - y[0][0], x[0][2] - y[0][2]);
                    let rr = r + q;
                    mid <= reach && dx * dx + dz * dz <= rr * rr
                }
                _ => false,
            })
        })
    }

    /// 0x2926C8: player `p`'s push shapes (+0x48B5E0's pairs into bin [18] spheres / [17] capsules, x mirrored by
    /// [64E440] -1, z negated, radii scaled by [64E314]): 3 on the body's place turned by its yaw, 2 on the pelvis, 0 on
    /// the chest, 1 at the neck unturned.
    fn push_shapes(&self, p: usize) -> [Shape; 4] {
        let s = self.s(p);
        let (d, e314) = (self.d[p], self.f.e314);
        let off = self.c.bones.get(usize::from(s.chr)).copied().unwrap_or_default();
        let rot = s.mp.poses[usize::from(s.mp.cur)].rot;
        let mirror = s.sc.e440 == -1;
        let mut out = [(0, [[0.0; 4]; 2], 0.0); 4];
        let mut put = |k: usize, m: &Mat| {
            let [kind, at] = s.sc.hp34[k];
            let at = usize::from(at);
            out[k] = match kind {
                1 => {
                    let Some(&[x, y, z, r]) = d.push_spheres.get(at) else { return };
                    (1, [m.apply([if mirror { -x } else { x }, y, -z], 1.0), [0.0; 4]], r * e314)
                }
                3 => {
                    let Some(&[x, y, z, x2, y2, z2, r]) = d.push_capsules.get(at) else { return };
                    let (x, x2) = if mirror { (0.0 - x, 0.0 - x2) } else { (x, x2) };
                    (3, [m.apply([x, y, -z], 1.0), m.apply([x2, y2, -z2], 1.0)], r * e314)
                }
                _ => return,
            };
        };
        let mut m = Mat::IDENTITY;
        m.translate([s.pos[0], s.pos[1] + s.mp.delta[1], s.pos[2]]);
        m.rot_y(s.sk.yaw);
        put(3, &m);
        m.rot_z(rot[2][2]);
        m.rot_y(rot[2][1]);
        m.rot_x(rot[2][0]);
        put(2, &m);
        m.translate(off[0]);
        m.rot_z(rot[0][2]);
        m.rot_y(rot[0][1]);
        m.rot_x(rot[0][0]);
        put(0, &m);
        m.translate(off[1]);
        // 0x378DE0: the rows but the origin back to the identity's
        (m.0[0], m.0[1], m.0[2]) = (Mat::IDENTITY.0[0], Mat::IDENTITY.0[1], Mat::IDENTITY.0[2]);
        put(1, &m);
        out
    }
}
