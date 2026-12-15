//! The walls (SLUS_200.71 0x2949E8, the motion task's after the skeletons): eight body points against the stage's
//! walls (crate::dead_or_alive::doa2::ground's 0x305E90), the way and depth of the deepest, the push off them (0x2A1B08: the skeleton's
//! nudge) and a fighter backing onto the foe near a wall (0x2A0EC8). Read op by op from the executable (doa2core RE.md
//! "Session 14").

use super::Ac;
use crate::dead_or_alive::doa2;
use crate::dead_or_alive::doa2::commands::NONE;
use crate::dead_or_alive::doa2::ground::{Ground, Wall};
use crate::dead_or_alive::doa2::vmath::{atan2, cos16, sin16};

/// 0x5A7D88: the wall throw rows (0x2B8D08): character, the actions of columns 0..3 and +0x10 (the wall behind, 0x2B8EA0
/// kind 0); +0xC (the reach) is 2.0 in every row, +0x14 (a lift) is read by the kinds not ported.
const WALL_THROW_ROWS: [(u8, [u16; 4], u8); 7] = [
    (4, [0x14D, 0x16B, 0x16D, 0x16F], 0),
    (4, [0x18D, 0x171, 0x173, 0x175], 1),
    (4, [0x195, 0x177, 0x179, 0x17B], 1),
    (4, [0x19D, 0x17D, 0x17F, 0x181], 0),
    (4, [0xFFFF, 0x15F, 0x161, 0x163], 0),
    (4, [0xFFFF, 0x165, 0x167, 0x169], 1),
    (17, [0x12A, 0x134, 0x136, 0x138], 0),
];

/// 0x5A7570: per stage that has a fall to a lower floor its kind (0 / 1; 2: a ground variant of its own) and the first
/// of its rows in 0x5A7360.. (one per ground variant [64E313]), with the drop (+8) 0x2B6B20 reads.
const FALL_STAGES: [(u8, i8, usize, f32); 23] = [
    (0, 0, 2, -3.0),
    (3, 1, 2, 0.0),
    (5, 2, 0, 0.0),
    (10, 0, 4, 0.0),
    (11, 1, 4, 0.0),
    (12, 0, 9, 0.0),
    (13, 1, 9, 0.0),
    (15, 0, 13, -1.0),
    (16, 1, 13, -1.0),
    (1, 0, 13, -1.0),
    (26, 1, 13, -1.0),
    (34, 0, 13, -1.0),
    (35, 1, 13, -1.0),
    (20, 0, 17, -1.0),
    (21, 0, 19, 0.0),
    (30, 1, 27, 0.0),
    (7, 0, 0, 0.0),
    (19, 2, 0, 0.0),
    (8, 0, 31, 0.0),
    (33, 1, 31, 0.0),
    (40, 2, 0, 0.0),
    (41, 0, 32, 0.0),
    (42, 1, 32, 0.0),
];

/// 0x5A7360..: the fall rows' way (+0xC), flag (+0xE: 0 takes the kind +0xF instead of the stage's).
const FALL_ROWS: [(u16, u8, i8); 33] = [
    (0x4000, 0, 0),
    (0x4000, 0, 0),
    (0, 1, 0),
    (0, 1, 0),
    (0, 1, 0),
    (0, 1, 0),
    (0, 1, 0),
    (0, 0, 0),
    (0, 0, 1),
    (0, 1, 0),
    (0x8000, 1, 0),
    (0x4000, 1, 0),
    (0xC000, 1, 0),
    (0, 1, 0),
    (0x4AE3, 1, 0),
    (0xF156, 0, 0),
    (0xF156, 0, 1),
    (0xE000, 0, 0),
    (0x2000, 0, 0),
    (0, 0, 0),
    (0, 0, 0),
    (0, 0, 0),
    (0, 0, 0),
    (0, 1, 0),
    (0, 1, 0),
    (0x4000, 1, 0),
    (0x4000, 1, 0),
    (0xC000, 1, 0),
    (0xC000, 1, 0),
    (0, 1, 0),
    (0, 1, 0),
    (0x8000, 1, 0),
    (0, 1, 0),
];

/// 0x2BC0B0 (0x28D820's for the tumbles 0x200..0x203): whether the stage's fall drags the tumble's start out: no fall
/// row (0x2B6A80 -1) or kind 2, a row of way 0, or a drop (0x2B6B20) that is not 0.
pub(in crate::dead_or_alive::doa2) fn slow_fall(f: &crate::dead_or_alive::doa2::commands::Fight) -> bool {
    let Some(&(_, kind, first, drop)) = FALL_STAGES.iter().find(|r| r.0 == f.e2e0) else { return true };
    if kind == 2 {
        return true;
    }
    let way = FALL_ROWS.get(first + usize::from(f.e313)).map_or(0, |r| r.0);
    way == 0 || drop != 0.0
}

/// 0x52F730: the bones the body points hang on, 0x52F740 their offsets, 0x52F7C0 their flags (+0x52)
const POINT_BONES: [usize; 8] = [2, 1, 9, 3, 13, 7, 14, 8];
const POINT_AT: [[f32; 3]; 8] = [[0.0, -0.1, -0.1], [0.0, 0.3, 0.1], [-0.05, -0.1, -0.05], [0.05, -0.1, -0.05], [0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3]];
const POINT_FLAGS: [u8; 8] = [8, 4, 2, 1, 8, 8, 4, 4];

impl Ac<'_> {
    /// 0x2949E8: both players against the walls (not with [64E452]; with [64EF60] and not [64EF62] only +0x40 cleared).
    /// Stage-specific coverage includes the stage 12 rim, stage 41 columns and several floor drops.
    /// Stage changes, some breakable objects and the other danger zones still need separate handling.
    pub(in crate::dead_or_alive::doa2) fn walls(&mut self, g: &Ground) {
        if self.f.e452 != 0 {
            return;
        }
        if self.f.ef60 != 0 && self.f.ef62 == 0 {
            for s in &mut self.f.sides {
                s.b40 = 0;
            }
            return;
        }
        self.f.f0e2 = 0;
        for s in &mut self.f.sides {
            (s.sk.nudged, s.f0e8, s.f0f0, s.fbc8) = (0, 0, 0, 0);
        }
        let mut join = 0;
        for p in 0..2 {
            self.me(p).b40 = 0;
            let (me, foe) = (self.s(p), self.s(p ^ 1));
            if ((me.state == 0xA && foe.state == 4) || (me.state == 0xB && foe.state == 6)) && me.sc.f100 == 0 {
                join = 1;
            }
        }
        if join == 0 && (self.s(0).b3f == 1 || self.s(1).b3f == 1) {
            // 0x2B95D8
            join = if self.s(0).fbb0 == 1 || self.s(1).fbb0 == 1 { 0 } else { 2 };
        }
        let (mut ang, mut dist) = ([0u32; 2], [0.0f32; 2]);
        for p in 0..2 {
            self.me(p).fc88 = -1;
            if self.no_walls(p) {
                continue;
            }
            let (mut flags, mut acc, mut through) = (0u8, [0.0f32; 2], false);
            // the stage's own wall (0x2BAA00): [64FBC8] 1, the first point's flag, its push; kind 0x12 lets it through
            // the points; its way and depth the deepest's so far
            let column = if self.f.e2e0 == 41 { column41(self.s(p).pos) } else { None };
            let wall = self.stage_wall(p);
            if let Some((_, a, d)) = wall {
                (dist[p], ang[p]) = (d, a);
            }
            if let Some((kind, a, d)) = wall.filter(|w| w.0 >= 8) {
                if kind == 0x12 {
                    through = true;
                } else {
                    let m = self.me(p);
                    (m.f0f0, m.fbc8, m.f0e8) = (a.wrapping_sub(0x4000), 1, kind);
                    flags = POINT_FLAGS[0];
                    acc = [acc[0] + d * sin16(a as i32), acc[1] + d * cos16(a as i32)];
                }
                let met = self.wall_met(p, kind);
                self.me(p).sk.nudged = i8::from(met);
            }
            for k in 0..8 {
                let at = self.s(p).sk.bones[POINT_BONES[k]].point(POINT_AT[k]);
                let mut w = self.wall_at(p, g, at);
                if w.kind < 8 {
                    if let Some((i, obstacle)) = column.and_then(|i| column_hit(i, self.s(p).pos, at).map(|wall| (i, wall))) {
                        self.me(p).fc88 = i as i32;
                        w = obstacle;
                    }
                }
                if w.kind < 8 {
                    continue;
                }
                if through {
                    flags |= POINT_FLAGS[k];
                    continue;
                }
                if flags == 0 {
                    let m = self.me(p);
                    (m.f0e8, m.f0f0) = (w.kind, w.angle.wrapping_sub(0x4000));
                    let met = self.wall_met(p, w.kind);
                    self.me(p).sk.nudged = i8::from(met);
                }
                flags |= POINT_FLAGS[k];
                if dist[p] < w.dist {
                    (dist[p], ang[p]) = (w.dist, w.angle);
                }
                acc = [acc[0] + w.dist * sin16(w.angle as i32), acc[1] + w.dist * cos16(w.angle as i32)];
            }
            self.me(p).b52 = flags;
            if !through && self.s(p).sk.nudged != 0 {
                // 0x2BB840: held ([64FBA0] 2 / 4, [64FC10] 1, 0x2A00B8) and moving more than 0.2 ([64B58C]) deep, the
                // wall it was thrown at ([64FC28], [64FC18])
                let s = self.s(p);
                if (s.fba0 == 2 || s.fba0 == 4) && s.fc10 == 1 && self.held_back(p) && !(s.vel[0] == 0.0 && s.vel[2] == 0.0) && 0.2 < dist[p] && s.fc28 >= 8 {
                    let (kind, way) = (u32::from(s.fc28), s.fc18);
                    let m = self.me(p);
                    (m.f0e8, m.f0f0) = (kind, way.wrapping_sub(0x4000));
                    let met = self.wall_met(p, kind);
                    self.me(p).sk.nudged = i8::from(met);
                }
                ang[p] = atan2(acc[0], acc[1]).into();
            }
            let s = self.s(p);
            if (s.b40 == 1 || s.b40 == 4) && (0xA..=0xB).contains(&s.state) && !self.stage_holds(p) && s.b56 == 0 {
                let m = self.me(p);
                m.sc.f240 = m.sc.f240.wrapping_add(1);
                m.b56 = m.sc.f240;
            }
        }
        let [e0, e1] = [0, 1].map(|p| self.s(p).sk.nudged);
        if join == 1 || (join == 2 && (e0 == 1) != (e1 == 1)) {
            let v = ((e0 as u8) | (e1 as u8)) as i8;
            self.f.f0e2 = v;
            for s in &mut self.f.sides {
                s.sk.nudged = v;
            }
            let k = usize::from(dist[0] < dist[1]);
            (dist, ang) = ([dist[k]; 2], [ang[k]; 2]);
        }
        for p in 0..2 {
            self.backed(p, &mut dist[p], &mut ang[p], g);
        }
        for p in 0..2 {
            // 0x2A1B08: the push off the wall into the skeleton's nudge
            let off = !(0.0 < dist[p]) || self.no_walls(p);
            let (sn, cs) = (sin16(ang[p] as i32), cos16(ang[p] as i32));
            self.me(p).sk.nudge = if off { [0.0; 3] } else { [-sn * dist[p], 0.0, -cs * dist[p]] };
        }
        for p in 0..2 {
            self.zone_held(p, g);
        }
    }

    /// 0x2BAA00: `p`'s stage wall (kind, way, depth): held ([64FBA0] 2 / 4, [64FC10] 1, 0x2A00B8) and moving not away
    /// from the place kept (0x5AE750), the wall it was thrown at ([64FC28], [64FC18]) at depth 0; else (unless over a
    /// danger zone's edge before the fall, [64FBB0] 1) stage 0x13's lower floor (with [64E32D] 1) for those in the
    /// tests 0xF / 0x10 (0x2BDED8): kind 9 past z -6, x 0.5 or x -8 (0x5A7CB0: the ways per side passed), both sides
    /// [64FCB0] 1 with [64FAA0] 1. shortcut: the held ones' fences ([64FBE0] with [64F108]), the danger zones' edges
    /// (the first switch, 0x2C5FA0), the other stages and stage 0x13's upper floor (its raised floor's cells) are not
    /// ported: no wall.
    fn stage_wall(&mut self, p: usize) -> Option<(u32, u32, f32)> {
        let s = self.s(p);
        if (s.fba0 == 2 || s.fba0 == 4) && s.fc10 == 1 && self.held_back(p) && !(s.vel[0] == 0.0 && s.vel[2] == 0.0) {
            let (dx, dz) = (s.x750[0] - s.pos[0], s.x750[2] - s.pos[2]);
            return (s.vel[0] * dx + s.vel[2] * dz <= 0.0).then_some((u32::from(s.fc28), s.fc18, 0.0));
        }
        if self.f.e312 == 0 && s.fbb0 == 1 {
            return None;
        }
        let [x, _, z] = s.pos;
        let both = || self.test(p, 0xF) || self.test(p, 0x10);
        let (fx, fz, depth) = match self.f.e2e0 {
            // 0x2BAF6C, 0x2BAFE4. The radius is measured from the arena centre.
            10 if both() => radial_wall(x, z - 4.0, 17.0)?,
            12 if self.test(p, 0xF) => radial_wall(x, z, 7.0)?,
            // 0x2BB2E0 and 0x2BB698. At a corner both components contribute.
            19 if self.f.e32d == 1 && both() => box_wall(x, z, [-8.0, 0.5], [f32::NEG_INFINITY, -6.0])?,
            40 if self.f.e32d == 0 && self.test(p, 0xF) => box_wall(x, z, [-4.5, 4.5], [-7.0, 7.0])?,
            _ => return None,
        };
        if s.faa0 == 1 {
            for s in &mut self.f.sides {
                s.sc.fcb0 = 1;
            }
        }
        Some((9, atan2(fx, fz).into(), depth))
    }

    /// 0x2B7CF8: +0x63 2 (a script's 0x17) is cleared but on the stages 2, 9, 0xD, 0x14, 0x18, 0x21, 0x24, 0x25,
    /// 0x29, 0x2A, 5 and 0x13 with [64E32D] 1.
    /// +0x40 4 (held by a wall 0xC / 0xD / 0x18): kept only for a blow into it ([64FBA0] 2 / 4, [64FC10] 1,
    /// [64FC40] 0, [64FC20] at most 3) on a stage whose walls hold (0x2BBDC0's list) and not in phase 4 for the side
    /// [64E4E4] or on stages 0xC / 0x29 then, the foe not held so nor [64FBB0]; stages 9, 2, 0xD, 0x14, 0x18, 0x25,
    /// 0x2A (5 with [64E32D] 1) keep it, 0xD / 0x2A (0x29 by its wall 0x18) but thrown (0xA / 0xB); else 1.
    /// shortcut: +0x63 2 on those stages (0x306940, 0x2BA4B0), 0x30BDC0 (stages 0x13 / 0x21 / 0x24) and 0x274CC0 (the stage
    /// below loaded in the other slot: always so in VERSUS) are not ported.
    fn zone_held(&mut self, p: usize, g: &Ground) {
        let (st, e32d, s, foe) = (self.f.e2e0, self.f.e32d, self.s(p), self.s(p ^ 1));
        if st == 36 {
            // 0x2B7E94 / 0x2B8294: either the scripted contact or a
            // physical hit can start the cage's per-player wall response.
            let hit = s.b40 == 4 || s.b63 == 2 && matches!(g.nearest(s.pos[0], s.pos[2], 3).kind, 0xC | 0xD | 0x18);
            if hit {
                self.me(p).sc.x0818 = 1;
                if let Some(c) = &mut self.f.cage {
                    c.impact[p] = u32::from(self.f.e3d0) * 3 / 2;
                }
            }
            if s.b63 == 2 {
                self.me(p).b63 = 0;
            }
        }
        if s.b63 == 2 && !(matches!(st, 2 | 9 | 0xD | 0x14 | 0x18 | 0x21 | 0x24 | 0x25 | 0x29 | 0x2A) || matches!(st, 5 | 0x13) && e32d == 1) {
            self.me(p).b63 = 0;
        }
        let s = self.s(p);
        if s.b40 != 4 {
            return;
        }
        let thrown_only = matches!(st, 0xD | 0x2A) || st == 0x29 && s.f0e8 == 0x18;
        let keep = if thrown_only {
            !(0xA..=0xB).contains(&s.state)
        } else if matches!(st, 9 | 2 | 0x14 | 0x18 | 0x25) || st == 5 && e32d == 1 {
            true
        } else {
            let holds = matches!(st, 0xA..=0xC | 0xF | 1 | 0x22 | 0x10 | 0x1A | 0x23 | 8 | 0x15 | 0x28 | 0x29) || st == 0x13 && e32d == 0;
            let open = st == 0x13 && e32d == 0;
            holds
                && matches!(s.fba0, 2 | 4)
                && s.fc10 == 1
                && (s.fc40 == 0 || open)
                && (f64::from(s.fc20) <= 3.0 || open && s.fc40 != 0)
                && !(self.f.e4e1 == 4 && (usize::from(self.f.e4e4) == p || matches!(st, 0xC | 0x29)))
                && foe.b40 != 4
                && foe.fbb0 == 0
        };
        if !keep {
            self.me(p).b40 = 1;
        }
    }

    /// 0x2B8478: `p` meets a wall of `kind`; +0x40: 1 held by it (the hit walls 0xA..0xD, 0x10, 0x11, 0x14, 0x15,
    /// 0x18; 4 on 0xC / 0xD / 0x18), 2 stopped, 3 passing through (0x2B8340: [64FBB0] 1 unless [64E312] or kind 0x12;
    /// 0xE with [64FB80]); whether the wall pushes it off ([64F0E0]).
    fn wall_met(&mut self, p: usize, kind: u32) -> bool {
        let s = self.s(p);
        if kind != 0x12 && self.f.e312 == 0 && s.fbb0 == 1 {
            self.me(p).b40 = 3;
            return false;
        }
        // moves 0x202C / 0x2211..0x2213 down (+0x4B 2) facing the wall are held early on (0x5A7E30 / 0x5A7E50 / 0x5A7E68)
        if matches!(s.b2c, 0x202C | 0x2211..=0x2213) && kind != 0xE && !(0x16..=0x17).contains(&kind) && s.b4b == 2 && !self.bedc0(p, s.b1c.wrapping_sub(s.f0f0.wrapping_sub(0x8000)), 3) {
            let early = match s.b2c {
                0x202C => 0x44,
                0x2211 => 0x31,
                0x2213 => 0x1E,
                _ => 0,
            };
            if s.fac8 < early {
                self.me(p).b40 = 1;
                return true;
            }
        }
        if !matches!(kind, 0xA..=0xD | 0x10 | 0x11 | 0x14 | 0x15 | 0x18) {
            let through = kind == 0xE && self.wall_flags(p).0 == 1;
            self.me(p).b40 = if through { 3 } else { 2 };
            return !through;
        }
        if self.wall_flags(p).1 != 1 {
            self.me(p).b40 = 2;
            return true;
        }
        let s = self.s(p);
        let mut off = false;
        if s.fbc8 == 0 && self.held_back(p) && !(s.vel[0] == 0.0 && s.vel[2] == 0.0) {
            off = self.bedc0(p, s.fc18.wrapping_sub(s.f0f0.wrapping_add(0x4000)), 2);
            if !off {
                let (dx, dz) = (s.x750[0] - s.pos[0], s.x750[2] - s.pos[2]);
                off = 1.0 < (dx * dx + dz * dz).sqrt();
            }
        }
        self.me(p).b40 = if off {
            2
        } else if matches!(kind, 0xC | 0xD | 0x18) {
            4
        } else {
            1
        };
        true
    }

    /// 0x2B5358: [64FB80] (a wall of kind 0xE lets `p` through) and [64FB88] (a hit wall holds it): [64FBB0] 1; the
    /// foe getting up with [64FC60] 1 (0x2B9600); falling (9) with [64FC60] 1 and [64FB61] 0 (holding with [64FBA0] 2 /
    /// 4); thrown (0xA / 0xB) on its first frames, +0x4A 0, +0x4B 2 / 3 (holding by the record's byte 0xC, 0x2BFE00) or
    /// with [64FBE0] and [64F108] 1; none with [64FB90], [64E312], [64FC00], the copy's +0x4B 1, [64FB80] none with
    /// [64FBA0] 2 / 4, the foe's [64FBB0] or in [64E4E1] 4 the side [64E4E4] without [64FBB0].
    fn wall_flags(&mut self, p: usize) -> (u8, u8) {
        let s = self.s(p);
        let (mut a, mut b) = (u8::from(s.fbb0 == 1), 0);
        if s.fc60 == 1 && self.foe_rising(p) && self.f.e312 == 0 {
            a = 1;
        }
        if s.state == 9 && s.fb61 == 0 && s.fc60 == 1 {
            a = 1;
            if s.fba0 == 2 || s.fba0 == 4 {
                b = 1;
            }
        }
        if (0xA..=0xB).contains(&s.state) {
            if s.sc.f108 == 0 && s.sc.f100 == 1 && s.b4a == 0 && (2..=3).contains(&s.b4b) {
                a = 1;
                if self.thrown_byte(p, 0xC) == 1 {
                    b = 1;
                }
            }
            if s.fbe0 == 1 && s.sc.f108 == 1 {
                b = 1;
            }
        }
        if s.fb90 == 1 || s.was2.b4b == 1 || self.f.e312 == 1 || s.fc00 == 1 {
            (a, b) = (0, 0);
        }
        if s.fba0 == 2 || s.fba0 == 4 || self.s(p ^ 1).fbb0 != 0 || (self.f.e4e1 == 4 && usize::from(self.f.e4e4) == p && s.fbb0 == 0) {
            a = 0;
        }
        let m = self.me(p);
        (m.fb80, m.fb88) = (a, b);
        (a, b)
    }

    /// 0x2B8378: `p` skips the walls: with [64E312] 1 unless [64FBB0] 2, with [64FBD8], getting up from a wall (0xD on
    /// 0xC4 / 0xC5), on 0x35 in 1, with [64FC00] 1 on a foe out of 0xA / 0xB or whose [64F100] is 1, or under test 0x14.
    fn no_walls(&self, p: usize) -> bool {
        let (s, foe) = (self.s(p), self.s(p ^ 1));
        (self.f.e312 == 1 && s.fbb0 != 2)
            || s.fbd8 == 1
            || (s.state == 0xD && s.action.wrapping_sub(0xC4) < 2)
            || (s.state == 1 && s.action == 0x35)
            || (s.fc00 == 1 && (!(0xA..=0xB).contains(&foe.state) || foe.sc.f100 as i8 == 1))
            || self.test(p, 0x14)
    }

    /// 0x2BCA68. For a held or thrown fighter the game checks all
    /// points at the height of the torso against stage 12's curved walls.
    fn wall_at(&self, p: usize, g: &Ground, mut at: [f32; 3]) -> Wall {
        if self.f.e2e0 == 12 {
            let s = self.s(p);
            if s.b4b >= 2 && !matches!(s.state, 1 | 0xD) || matches!(s.state, 4 | 6 | 0xA | 0xB) {
                at[1] = s.place[0][1];
            }
            if let Some(w) = curved_wall(at) {
                return w;
            }
        }
        g.wall(at[0], at[2])
    }

    /// 0x2B5A50 (the fight frame's after the hits): the edges (0x2B5D00) and walls (0x2B5F48); a side they let fall
    /// ([64FBCA]; not the winner's foe in the win phase: [64FBD8] 1 instead) falls to the lower floor (0x2B6EE0,
    /// [64FBCA] 2, [64E312] 1) on stages 0xC / 0x29 at once, else once its place is at most 0x2B6B20's drop over its
    /// floor; [64FBCA] 2 becomes 3. With [64E312] 1 (and [64FBCA] not past 2) 0x29DFE0 (on the fall's frame) and
    /// 0x2B5660 for both sides. shortcut: [64FBBA] 2 (0x2B5B08) is not ported.
    pub(in crate::dead_or_alive::doa2) fn zones(&mut self, tiers: &[Ground]) {
        let Some(g) = doa2::ground(self.f, tiers) else {
            return;
        };
        let g: &Ground = &g;
        let mut slot = -1;
        self.edges(g, &mut slot);
        self.walled(g, &mut slot);
        if slot >= 0 {
            self.f.fbca = slot;
        }
        if self.f.e4e1 == 4 && self.f.e312 == 0 && self.f.fbca != self.f.e4e4 as i8 {
            if let Some(p) = [0, 1].into_iter().find(|&p| p == self.f.fbca as u8 as usize) {
                self.me(p).fbd8 = 1;
            }
            self.f.fbca = -1;
        }
        match self.f.fbca {
            k @ 0..=1 => {
                let p = k as usize;
                if matches!(self.f.e2e0, 0xC | 0x29) || self.f.fbba == 2 || self.s(p).place[0][1] <= self.floor(p, g) + self.drop() {
                    if self.f.e2e0 == 12 && tiers.len() >= 8 {
                        through_window(self.f, p);
                    } else {
                        self.fall_off();
                    }
                    (self.f.fbca, self.f.e312) = (2, 1);
                }
            }
            2 => self.f.fbca = 3,
            _ => {}
        }
        // (the fall to the lower floor switched the ground)
        let Some(g) = doa2::ground(self.f, tiers) else {
            return;
        };
        let g: &Ground = &g;
        if self.f.e312 == 1 {
            if self.f.fbca == 2 {
                self.fell(0, g);
                self.fell(1, g);
            }
            self.below(0);
            self.below(1);
        }
        // 0x2B5220, after the wall task consumes this frame's move flags.
        // A later script can set a fresh request for the next tick.
        for s in &mut self.f.sides {
            s.b63 = 0;
        }
    }

    /// 0x2B6B20: how far under its floor a falling side's place gets before it drops to the lower floor (0x5A7570's
    /// row of the stage, +8).
    fn drop(&self) -> f32 {
        FALL_STAGES.iter().find(|r| r.0 == self.f.e2e0).map_or(0.0, |r| r.3)
    }

    /// 0x2B6EE0: the fall to the lower floor, by the stage's kind (0x2B6A80: 0x5A7570's row); kind 2 (stages 5, 19, 40):
    /// the ground's variant [64E313] flipped (0x2B6EB8), [64FBBA] 0, the ground loaded again (0x3053B8:
    /// crate::dead_or_alive::doa2::frame takes [64E313]'s), [64E32D] = [64E313] (0x2B6B80). shortcut: kinds 0 / 1 (the
    /// other danger zones' falls), [64FBBC] and 0x3053B8's [650784] /
    /// [650788] are not ported.
    fn fall_off(&mut self) {
        if self.f.e2e0 == 21 && self.f.e313 < 3 {
            self.f.e313 += 1;
            (self.f.fbba, self.f.e32d) = (0, self.f.e313);
        } else if matches!(self.f.e2e0, 5 | 19 | 40) {
            self.f.e313 ^= 1;
            (self.f.fbba, self.f.e32d) = (0, self.f.e313);
        }
    }

    /// 0x29DFE0 (on the fall's frame): a side tumbling (+0x4C 1) its tumble's start (0x29F818, once: [64F468] 3) and
    /// where it comes down (0x29FA00).
    fn fell(&mut self, p: usize, g: &Ground) {
        if self.s(p).b4c == 1 {
            if self.s(p).f468 != 3 {
                self.tumble_off(p);
                self.me(p).f468 = 3;
            }
            self.tumble_aim(p, g);
        }
    }

    /// 0x2B5660 (each frame after a fall to the lower floor): the other side jumps down after it (0x33, [64FB68] 3,
    /// facing where the foe lands 0x531C00) once that one is held back (+0x4C 1, 0x2A00B8) or down there ([64FBB0] 2),
    /// on stage 19 from the last fence hit (0x339A00, 0.2 lower; [64FBEA] = `p`) when the foe fell with [64FB90] on
    /// the lower floor: placed there, its floor [64F490] that, [64FCB0] 1; not while a fall is pending ([64FBCA] 0 /
    /// 1), in its 0x33, off its feet (+0x4C) or down there itself; in the win phase the loser instead [64FBB0] 2,
    /// [64FBD8] 1. Else no next action, +0x5B 0. shortcut: stage 0x15 (0x3404F0, the fence 0x2D..) and stages 0x10 /
    /// 0x1A / 0x23 (0x2BD210) are not ported.
    fn below(&mut self, p: usize) {
        let q = p ^ 1;
        let s = self.s(p);
        let idle = s.state == 1 && s.action == 0x33 || (self.f.fbca as u8) < 2 || self.f.e4e1 == 2 && s.health == 0 || s.b4c != 0 || s.fbb0 == 2;
        if idle || !(self.s(q).b4c == 1 && self.held_back(q) || self.s(q).fbb0 == 2) {
            let m = self.me(p);
            (m.b5b, m.next) = (0, NONE);
            return;
        }
        if self.f.e4e1 == 4 && p != usize::from(self.f.e4e4) && s.health == 0 {
            let m = self.me(p);
            (m.fbb0, m.fbd8) = (2, 1);
            return;
        }
        if self.f.e2e0 == 0x13 && self.f.e32d == 1 && self.s(q).fb90 == 1 {
            let at = self.f.s19.at;
            self.f.x740 = [at[0], at[1] - f32::from_bits(0x3E4C_CCCD), at[2]];
            self.f.fbea = p as i8;
        }
        if self.f.fbea != -1 {
            let at = self.f.x740;
            let m = self.me(p);
            let (dx, dz) = (at[0] - m.pos[0], at[2] - m.pos[2]);
            if 0.0 <= (dx * dx + dz * dz).sqrt() {
                (m.f490, m.sc.fcb0, m.pos) = (at[1], 1, at);
            } else {
                m.pos[1] = m.f490;
            }
        }
        let m = self.me(p);
        (m.b42, m.fb68) = (0, 3);
        self.set_action(0x33, p, 0);
        let (to, at) = (self.s(q).x1c00, self.s(p).pos);
        let m = self.me(p);
        (m.b14, m.fbb0) = (u32::from(atan2(-(to[2] - at[2]), to[0] - at[0])), 1);
    }

    /// 0x2B5D00: per side over a danger zone's edge ([64FBB0], or +0x40 3) not yet off it (+0x4C 0) and off its feet
    /// (0x2B6860): a wall throw (0x2B8EA0 kind 1; +0x4C 1, slot in states 4 / 6), else on stage 0x13's lower part
    /// (+0x52 0xF, not 0x2BD550's corners) +0x4C 1 and the tumble (0x2B8978; slot), else back on the ground (0x2B6988)
    /// with nothing pending its [64FBB0] / +0x4C / [64FCA8] 0 ([64FBEA] -1); then [64FBB0] 1 and 0x2BBFC0. After the
    /// fall ([64E312]) one off its feet on [64FBB0] tumbles. shortcut: 0x2B9288 (the raised floors' cells)
    /// and the tail 0x2B9488 (for [64FBBA]) are not ported.
    fn edges(&mut self, g: &Ground, slot: &mut i8) {
        for p in 0..2 {
            let s = self.s(p);
            if self.f.e312 != 0 {
                if s.b4c == 0 && s.fbb0 == 1 && self.off_feet(p) {
                    self.me(p).b4c = 1;
                    self.tumble(p, g);
                }
                continue;
            }
            if s.b40 != 3 && s.fbb0 == 0 {
                continue;
            }
            if s.b4c == 0 && self.off_feet(p) {
                if self.wall_throw(p, 1) {
                    self.me(p).b4c = 1;
                    if matches!(self.s(p).state, 4 | 6) {
                        *slot = p as i8;
                    }
                } else if s.b52 == 0xF && !self.corner(p) {
                    self.me(p).b4c = 1;
                    self.tumble(p, g);
                    *slot = p as i8;
                } else if self.on_ground(p) {
                    let f = &self.f;
                    if f.e312 == 0 && f.fbca == -1 && f.fbba == 0 && s.fb90 == 0 && !matches!(s.f0e8, 8 | 9 | 0xE | 0x16 | 0x17) {
                        let fbca = f.fbca;
                        self.f.fbea = fbca;
                        let m = self.me(p);
                        (m.b4c, m.fbb0, m.fca8) = (0, 0, 0);
                        continue;
                    }
                    self.edge_fall(p, g);
                }
            }
            if self.s(p).fbb0 == 0 {
                self.me(p).fbb0 = 1;
                self.falls_from(p, g);
            }
        }
    }

    /// 0x2B8EA0 kinds 1, 3, 5, 6 (table 0x6344C0): whether `p` is in a wall throw: in states 4 / 6 by its own row
    /// (0x2B8D08 kind 1 / 2: kinds 1 / 5), in 0xA / 0xB by the thrower's (kind 5 / 6 / 7: kinds 1, 5 / 3 / 6).
    /// shortcut: kinds 0, 2 and 4 (the throws turned into wall throws: their lift, next actions, 0x2CEB08 / 0x2C60B8)
    /// are not ported: they answer no.
    pub(super) fn wall_throw(&self, p: usize, kind: u8) -> bool {
        let st = self.s(p).state;
        let (own, thrower) = match kind {
            1 => (Some(1), 5),
            3 => (None, 6),
            5 => (Some(2), 6),
            6 => (None, 7),
            _ => return false,
        };
        matches!(st, 4 | 6) && own.is_some_and(|k| self.wall_throw_row(p, k).is_some()) || (0xA..=0xB).contains(&st) && self.wall_throw_row(p, thrower).is_some()
    }

    /// 0x2BC250 (the fight frame's instead of the state machines for a side with [64FBB0]): a move's end (+0x3B 1,
    /// 0x2CE1C8); down from a fall (+0x4C 2) unless in a wall throw (0x2B8EA0 kind 3): +0x4C 0, [64FBB0] 2 (the foe's
    /// too in kind 4), state 1's 0x33 / 0x37 turned away (0x2C05E0) to 0x3D, else the move's end; +0x46 0. Else with
    /// [64F108] the throw's wall step (kind 2), or with +0x3B 2 a next wall throw (kind 1: +0x3B 3; a throw's or hold's
    /// next against a thrown foe, 0x2CEB08). Then 0x2BC118.
    pub(super) fn zone_frame(&mut self, p: usize, g: &Ground) {
        let s = self.s(p);
        if s.b3b == 1 {
            self.move_end(p);
        } else if s.b4c == 2 {
            if !self.wall_throw(p, 3) {
                let m = self.me(p);
                (m.b4c, m.fbb0) = (0, 2);
                if self.wall_throw(p, 4) {
                    let q = self.me(p ^ 1);
                    (q.b4c, q.fbb0) = (0, 2);
                } else if self.s(p).state == 1 && matches!(self.s(p).action, 0x33 | 0x37) && self.turned(p) {
                    self.set_action(0x3D, p, 0);
                } else {
                    self.move_end(p);
                }
                self.me(p).b46 = 0;
            }
        } else if s.sc.f108 == 1 {
            self.wall_throw(p, 2);
        } else if s.b3b == 2 && s.next != NONE && self.wall_throw(p, 1) {
            self.me(p).b3b = 3;
            if matches!(self.state_of(self.s(p).next, p), 4 | 6) && (0xA..=0xB).contains(&self.s(p ^ 1).state) {
                self.throw_next(p, g);
            }
        }
        self.zone_end();
    }

    /// 0x2BC118: both sides' falls over ([64FBB0] 2; one in state 1 / 9 only once kept there, [64FBD8]): [64FBB0] /
    /// [64FCA8] 0, a downed side's +0x35 / +0x37 (0x2C12F0), [64E312] 0, [64FBEA] / [64FBCA] -1, [64FBBA] 0.
    /// shortcut: [64FBBC] (0 here) is not kept.
    fn zone_end(&mut self) {
        if self.s(0).fbb0 != 2 || self.s(1).fbb0 != 2 || (0..2).any(|p| matches!(self.s(p).state, 1 | 9) && self.s(p).fbd8 != 1) {
            return;
        }
        for p in 0..2 {
            let m = self.me(p);
            (m.fbb0, m.fca8) = (0, 0);
            if m.state == 0xC {
                let q = self.facing_quarter_after_b35(p);
                self.me(p).b37 = q;
            }
        }
        (self.f.e312, self.f.fbea, self.f.fbca, self.f.fbba) = (0, -1, -1, 0);
    }

    /// 0x2B8D08: the wall throw row (0x5A7D88: 7 rows, by character and the action in column `k` & 3) of `p`'s own
    /// character and action (`k` < 4), or of the foe's character and `p`'s action - 1.
    fn wall_throw_row(&self, p: usize, k: u8) -> Option<usize> {
        let s = self.s(p);
        let (chr, a) = if k < 4 { (s.chr, s.action) } else { (self.s(p ^ 1).chr, s.action.wrapping_sub(1)) };
        WALL_THROW_ROWS.iter().position(|r| r.0 == chr && r.1[usize::from(k & 3)] == a)
    }

    /// 0x2B8EA0 kind 0 (not on stage 0x28, nor 0x13 with [64E32D] 0): `p`'s throw of a wall throw row's column 0
    /// turns into the row's column 1 (the foe + 1, both their states, [64FBB0] 1) when the first wall (0x306E88) from
    /// the foe along `p`'s +0x14 + 0x4000 (+ 0x8000 by the row's +0x10) is within the row's 2.0: kind 0xE, or 0xC /
    /// 0xD / 0x18 on the stages 1, 8, 0xF, 0x10, 0x1A, 0x22 and 0x23.
    pub(super) fn wall_throw_start(&mut self, p: usize, g: &Ground) -> bool {
        let st = self.f.e2e0;
        if st == 0x28 || st == 0x13 && self.f.e32d == 0 {
            return false;
        }
        let Some(i) = self.wall_throw_row(p, 0) else { return false };
        let (_, cols, back) = WALL_THROW_ROWS[i];
        let mut way = self.s(p).b14.wrapping_add(0x4000);
        if back == 1 {
            way = way.wrapping_add(0x8000);
        }
        let foe = self.s(p ^ 1);
        let (kind, d) = g.first_hit(foe.pos[0], foe.pos[2], way, 0);
        let near = kind == 0xE || matches!(kind, 0xC | 0xD | 0x18) && matches!(st, 1 | 8 | 0xF | 0x10 | 0x1A | 0x22 | 0x23);
        if !near || !(d < 2.0) {
            return false;
        }
        let q = p ^ 1;
        (self.me(p).action, self.me(q).action) = (cols[1], cols[1].wrapping_add(1));
        for i in [p, q] {
            let st = self.state_of(self.s(i).action, i);
            let s = self.me(i);
            (s.state, s.fbb0) = (st, 1);
        }
        true
    }

    /// 0x2BBF60: whether a wall of kind `k` holds a thrown fighter: not 0x14 / 0x15, nor 0xC / 0xD / 0x18 on stage 0x25.
    pub(super) fn wall_holds(k: u8, stage: u8) -> bool {
        match k {
            0x14 | 0x15 => false,
            0xC | 0xD | 0x18 => stage != 0x25,
            _ => true,
        }
    }

    /// 0x2BB950: a wall throw's foe `q` falls into its wall's danger zone: a wall of kind 0xC / 0xD / 0x18 ([64FC28]) on
    /// the stages 1, 8, 0xA..0xD, 0xF, 0x10, 0x15, 0x1A, 0x22, 0x23, 0x28..0x2A (0x13 with [64E32D] 0) and test 0x12.
    pub(super) fn wall_holds_foe(&self, q: usize) -> bool {
        let st = self.f.e2e0;
        let zone = matches!(st, 1 | 8 | 0xA..=0xD | 0xF | 0x10 | 0x15 | 0x1A | 0x22 | 0x23 | 0x28..=0x2A) || st == 0x13 && self.f.e32d == 0;
        matches!(self.s(q).fc28, 0xC | 0xD | 0x18) && zone && self.test(q, 0x12)
    }

    /// 0x2B7938 (table 0x634430 by stage - 1): the place a wall throw's foe `q` meets its wall (0x5AE750) snapped by
    /// the stage: 10 / 11 x to the middle of its 3.75 step (walls 0xC / 0xD / 0x18 / 0x10 / 0x11); 21 with [64E32D] 2
    /// x to 1.47681 + 3 x round((x - 1.47681) / 3) within -9..2 (wall 0xC), with 3 to the nearest of 0x5A78B0 (0x10 /
    /// 0x11); else to the nearest point of the stage's list (0x2B7898; 18 / 27 by their walls, the others by 0x10 /
    /// 0x11).
    pub(super) fn wall_snap(&mut self, q: usize) {
        const S13: [[f32; 2]; 6] = [[2.33577, -37.645], [-2.33577, -37.645], [-10.93458, 14.2497], [-6.37337, 14.2497], [6.37337, 14.2497], [10.93458, 14.2497]];
        const S1: [[f32; 2]; 8] =
            [[26.96288, -21.42215], [23.36651, -21.26052], [23.10295, -21.50039], [22.94128, -25.09677], [24.44405, 2.71528], [24.18046, 2.47541], [24.01885, -1.12096], [24.25872, -1.38453]];
        const S16: [[f32; 2]; 4] = [[3.78041, -4.86899], [3.85887, -3.24088], [4.17119, 3.2396], [4.24975, 4.86971]];
        const S18: [[f32; 2]; 8] = [[-6.44, 6.87], [-5.0, 8.76], [-2.35, 9.62], [-0.39, 9.18], [3.15, 8.38], [5.21, 8.07], [7.0, 6.1], [8.75, 1.02]];
        const S21: [[f32; 2]; 11] = [
            [-32.05287, 23.45698],
            [-28.4538, 23.53865],
            [-24.85473, 23.62033],
            [-21.25566, 23.702],
            [-17.65658, 23.78367],
            [-14.05751, 23.86535],
            [-10.45843, 23.94702],
            [-6.85936, 24.0287],
            [-3.26029, 24.11037],
            [0.33879, 24.19205],
            [3.93786, 24.27372],
        ];
        const S24: [[f32; 2]; 2] = [[3.0, 0.0], [3.0, 4.25]];
        let k = self.s(q).fc28;
        let side = matches!(k, 0x10 | 0x11);
        let straight = matches!(k, 0xC | 0xD | 0x18);
        let at = &mut self.f.sides[q].x750;
        let points: &[[f32; 2]] = match self.f.e2e0 {
            0xA | 0xB if straight || side => {
                let step = 3.75;
                at[0] = ((at[0] / step).floor() + 0.5) * step;
                return;
            }
            0xD if side => &S13,
            1 | 0xF | 0x22 if side => &S1,
            0x10 | 0x1A | 0x23 if side => &S16,
            0x12 if straight => &S18,
            0x1B if straight || side || matches!(k, 0xA | 0xB | 0x14 | 0x15) => &S18,
            0x15 if self.f.e32d == 2 && k == 0xC => {
                let c = f32::from_bits(0x3FBD_081C);
                at[0] = ((at[0] - c) / 3.0 + 0.5).floor().clamp(-9.0, 2.0) * 3.0 + c;
                return;
            }
            0x15 if self.f.e32d == 3 && side => &S21,
            0x18 if side => &S24,
            _ => return,
        };
        let mut best: Option<(f32, [f32; 2])> = None;
        for &pt in points {
            let d = ((pt[0] - at[0]) * (pt[0] - at[0]) + (pt[1] - at[2]) * (pt[1] - at[2])).sqrt();
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, pt));
            }
        }
        if let Some((_, pt)) = best {
            (at[0], at[2]) = (pt[0], pt[1]);
        }
    }

    /// 0x2B6860 (by state, table 0x634340): `p` off its feet: states 1 / 0xE +0x42 3; 2 +0x42 3, or +0x42 0 not
    /// lifted (+0x4B 3); 4 / 6 / 0xA / 0xB [64F108] 1, or [64F100] 1 not lifted; 9 down (+0x46 4), or not lifted with
    /// +0x46 0, or +0x3B 1 on 0x208 / 0x209; others not lifted.
    fn off_feet(&self, p: usize) -> bool {
        let s = self.s(p);
        match s.state {
            1 | 0xE => s.b42 == 3,
            2 => s.b42 == 3 || s.b42 == 0 && s.b4b != 3,
            4 | 6 | 0xA | 0xB => s.sc.f108 == 1 || s.sc.f100 == 1 && s.b4b != 3,
            9 => s.b46 == 4 || s.b46 == 0 && s.b4b != 3 || s.b3b == 1 && (0x208..=0x209).contains(&s.action),
            _ => s.b4b != 3,
        }
    }

    /// 0x2B6988: `p` on the ground: not lifted (+0x4B 3), or in state 9 down (+0x46 4), in 1 / 2 / 0xE landed (+0x42 3).
    fn on_ground(&self, p: usize) -> bool {
        let s = self.s(p);
        s.b4b != 3
            || match s.state {
                9 => s.b46 == 4,
                1 | 2 | 0xE => s.b42 == 3,
                _ => false,
            }
    }

    /// 0x2BD550: stage 0x13's upper floor (+0x52 0xF, [64E32D] 0): in its three corners (z < -3.6 and x > 2.8 or
    /// x < -10.4; z > -3.6 with -10.4 < x < 2.8) the wall 0xE ([64F0E8]) at way 0x8000 / 0 / 0x4000 ([64F0F0]).
    fn corner(&mut self, p: usize) -> bool {
        let s = self.s(p);
        if s.b52 != 0xF || self.f.e2e0 != 0x13 || self.f.e32d != 0 {
            return false;
        }
        let (x, z) = (s.pos[0], s.pos[2]);
        let way = if z < -3.6 && 2.8 < x {
            0x8000
        } else if z < -3.6 && x < -10.4 {
            0
        } else if x < 2.8 && -10.4 < x && -3.6 < z {
            0x4000
        } else {
            return false;
        };
        let m = self.me(p);
        (m.f0e8, m.f0f0) = (0xE, way);
        true
    }

    /// 0x2B8A88. A grounded body partly across the edge uses the second
    /// fall row. Keep it within a quarter turn of the wall normal.
    fn edge_fall(&mut self, p: usize, g: &Ground) {
        let s = self.s(p);
        if !matches!(s.state, 0xA | 0xB) {
            self.me(p).fbd0 = 0;
        }
        self.me(p).fba8 = 5;
        let body = u32::from(self.body_way(p));
        let wall = match self.f.e2e0 {
            1 | 15 | 34 => {
                if s.pos[0] < -s.pos[2] {
                    0x8AAA
                } else {
                    0xFFFF_D555
                }
            }
            16 | 26 | 35 => 0x838E,
            _ if s.f0e8 < 8 => {
                let w = g.nearest(s.pos[0], s.pos[2], 3);
                if w.kind < 8 {
                    s.f0f0
                } else {
                    w.angle.wrapping_add(if w.dist > 0.0 { 0x8000 } else { 0 }).wrapping_sub(0x4000)
                }
            }
            _ => s.f0f0,
        };
        let foe = self.s(p ^ 1);
        let facing = u32::from(atan2(-(foe.pos[2] - s.pos[2]), foe.pos[0] - s.pos[0]));
        let behind = facing.wrapping_sub(wall) as u16 >= 0x8000;
        let way = match body.wrapping_sub(wall) as u16 {
            0x2001..=0x5FFF => wall.wrapping_add(if behind { 0x2000 } else { 0x6000 }),
            0xA001..=0xDFFF => wall.wrapping_add(if behind { 0xA000 } else { 0xE000 }),
            _ => body,
        };
        let m = self.me(p);
        (m.f0f0, m.b1c) = (wall, way);
        self.tumble_start(p, 1, g);
        self.me(p).fca8 = 1;
    }

    /// 0x2B8978: `p` tumbles off the edge (not in state 1's 0x33, nor by a wall throw 0x2B8EA0 kind 1): [64FBD0] 0,
    /// [64FBA8] 3; the first time ([64FCA8] 0) its way by its body (0x2C59A0) and the fall 0x2B87E0 kind 0,
    /// [64FCA8] 1; again [64FBA0] 3. shortcut: [64FBD0] in states 0xA / 0xB (0x2CDED8) is not ported.
    fn tumble(&mut self, p: usize, g: &Ground) {
        let s = self.s(p);
        if s.state == 1 && s.action == 0x33 || self.wall_throw(p, 1) {
            return;
        }
        let m = self.me(p);
        (m.fbd0, m.fba8) = (0, 3);
        if m.fca8 == 1 {
            m.fba0 = 3;
            return;
        }
        let way = self.body_way(p);
        self.me(p).b1c = u32::from(way);
        self.tumble_start(p, 0, g);
        self.me(p).fca8 = 1;
    }

    /// 0x2C59A0: the way `p`'s body lies: from its place (0x531B80) to the pelvis's y axis (0x531170) when that leans
    /// more than it stands (by the pelvis's z axis 0x531150 in the guard / hit states, turned round upside down; else
    /// +0x1C as it is), turned round unless +0x35.
    fn body_way(&self, p: usize) -> u16 {
        let s = self.s(p);
        let pl = s.place[0];
        let v = [s.sk.up[0] - pl[0], s.sk.up[1] - pl[1], s.sk.up[2] - pl[2]];
        let flat = (v[0] * v[0] + v[2] * v[2]).sqrt();
        let (x, z) = if flat < v[1].abs() {
            if !((7..=0xB).contains(&s.state) || s.state == 0xF) {
                return s.b1c as u16;
            }
            let w = [s.sk.fwd[0] - pl[0], s.sk.fwd[2] - pl[2]];
            if v[1] < 0.0 {
                (-w[0], -w[1])
            } else {
                (w[0], w[1])
            }
        } else if s.b35 != 0 {
            (v[0], v[2])
        } else {
            (-v[0], -v[2])
        };
        atan2(-z, x)
    }

    /// 0x2B87E0: `p` starts falling off (row `k` of 0x5A7D78): out of a wall ([64F0E8] < 8) [64F0F0] by the nearest
    /// wall (0x307D18; turned round when in front of it) - 0x4000; +0x14 its +0x1C, its height its place's; the
    /// reaction by +0x35 (lifted) and whether it is turned from the wall (0x2BEDC0 kind 1: +0x45 0xA, else 0xB).
    fn tumble_start(&mut self, p: usize, k: usize, g: &Ground) {
        const FALLS: [[u16; 4]; 2] = [[0x200, 0x202, 0x201, 0x203], [0x21F, 0x222, 0x221, 0x220]];
        let s = self.s(p);
        if s.f0e8 < 8 {
            let w = g.nearest(s.pos[0], s.pos[2], 3);
            if w.kind >= 8 {
                let way = if 0.0 < w.dist { w.angle.wrapping_add(0x8000) } else { w.angle };
                self.me(p).f0f0 = way.wrapping_sub(0x4000);
            }
        }
        let m = self.me(p);
        (m.b14, m.pos[1]) = (m.b1c, m.place[0][1]);
        let turned = self.bedc0(p, self.s(p).b1c.wrapping_sub(self.s(p).f0f0), 1);
        let row = FALLS.get(k).copied().unwrap_or_default();
        let lifted = usize::from(self.s(p).b35 == 1) * 2;
        let (b45, a) = if turned { (0xA, row[lifted]) } else { (0xB, row[lifted + 1]) };
        self.me(p).b45 = b45;
        self.fall(a, p);
    }

    /// 0x2B5A50 (the fight frame's after the hits): 0x2B5F48: per player held by a wall (+0x40 1 / 4) its wall reaction:
    /// +0x36 1 when the pelvis's y axis is below bone 2's height (0x531170 + 16p, 0x531B80 + 0x20p), +0x1C its way
    /// (from the place 0x531B80 to 0x531150), 0x2BEDC0 kind 1; with [64FBA0] 2 / 4 the reaction 0x2BA4F8 of kind 5
    /// after a blow into the wall ([64FC10] 1, [64FC40] set), 7 on a wall 0x2BBDC0 breaks, else 0; else by its move
    /// (0x2BA5C8); then (not with [64FBB0]) after the blow its side by [64FC40], its yaw to the wall and the place it
    /// met it (0x5AE750), else turned by [652E70]; [64FBD0] 0, [64FBA8] 1, [64FB90] 1. On +0x40 4 (walls 0xC / 0xD /
    /// 0x18) a blow on a danger zone's stage falls (`zone_hit`; stage 0x13 with [64E32D] 0 and [64FC40]: kind 5), no
    /// damage. shortcut: 0x2B5D00 (the raised floors, 0x2B9288 / 0x2B6860 / 0x2B6988), [64FBCA] / [64FBBA]
    /// (0x2B5AA8..), 0x2B4D68 and the stage objects (0x30A9A0, stages 13, 41, 42) are not ported.
    fn walled(&mut self, g: &Ground, slot: &mut i8) {
        for p in 0..2 {
            let s = self.s(p);
            let st = self.f.e2e0;
            if !matches!(s.b40, 1 | 4) {
                continue;
            }
            if matches!(st, 0xD | 0x29 | 0x2A) && !(st == 0x29 && s.f0e8 != 0x18) && (0xA..=0xB).contains(&s.state) {
                continue;
            }
            let b36 = u8::from(!(0.0 <= s.sk.up[1] - s.place[0][1]));
            let pl = s.place[0];
            let mut way = u32::from(atan2(-(s.sk.fwd[2] - pl[2]), s.sk.fwd[0] - pl[0]));
            if b36 == 1 {
                way = (way + 0x8000) & 0xFFFF;
            }
            (self.me(p).b36, self.me(p).b1c) = (b36, way);
            self.bedc0(p, way.wrapping_sub(s.f0f0), 1);
            let blow = s.fc10 == 1 && s.fc40 != 0;
            let danger = matches!(s.fba0, 2 | 4);
            let thirteen = st == 0x13 && self.f.e32d == 0;
            // 0x2B61C4 / 0x2B6220
            let zone = s.b40 == 4 && danger && !(thirteen && blow) && (matches!(st, 1 | 8 | 0xA..=0xC | 0xF | 0x10 | 0x15 | 0x1A | 0x22 | 0x23 | 0x28) || thirteen || st == 0x29 && s.f0e8 != 0x18);
            let a = if zone {
                self.zone_hit(p, g, slot)
            } else if danger {
                self.wall_reaction(
                    p,
                    if blow {
                        5
                    } else if !self.breaks(s.fc28) {
                        7
                    } else {
                        0
                    },
                )
            } else if matches!(s.b2c, 0x202C | 0x2211 | 0x2213) {
                // 0x2BA5C8: by the move's frames [64FAC8 + 2p]
                let list: &[(u16, u16)] = match s.b2c {
                    0x202C => &[(0x44, 0x253), (0x33, 0x252), (0x2A, 0x251), (0x24, 0x253), (0x1C, 0x252), (1, 0x251)],
                    0x2211 => &[(0x31, 0x252), (0x2A, 0x251), (0x23, 0x253), (0x1D, 0x252), (1, 0x251)],
                    _ => &[(0x1E, 0x252), (0x15, 0x251), (0xD, 0x253), (7, 0x252), (1, 0x251)],
                };
                list.iter().find(|e| s.fac8 >= e.0).map_or(NONE, |e| e.1)
            } else {
                self.wall_reaction(p, if s.b2c == 0x2212 { 6 } else { 0 })
            };
            self.fall(a, p);
            let s = self.s(p);
            // 0x2B654C: on +0x40 4 the blow's damage by 0x5A7790's row [64E5A8] (always 2): [64FBA0] 4 0.16 x
            // [64FBD0] + 4, 2 10
            if s.b40 == 4 && !zone && !(thirteen && blow) {
                match s.fba0 {
                    4 => self.me(p).fce8 = (f32::from(s.fbd0) * f32::from_bits(0x3E23_F141) + 4.0) as i32 as u16,
                    2 => self.me(p).fce8 = 10,
                    _ => {}
                }
            }
            if s.fbb0 == 0 {
                let m = self.me(p);
                if matches!(s.fba0, 2 | 4) && s.fc10 == 1 {
                    match s.fc40 {
                        1 => m.b3a = 0,
                        2 => m.b3a = 1,
                        _ => {}
                    }
                    let behind = matches!(s.b45, 1 | 4 | 6 | 9 | 0xB);
                    m.b14 = if behind { s.fc18.wrapping_sub(0x4000) } else { s.fc18.wrapping_add(0x4000) };
                    (m.pos[0], m.pos[2]) = (s.x750[0], s.x750[2]);
                } else {
                    m.b14 = if s.x2e70 == 1 { s.f0f0.wrapping_add(0x8000) } else { s.f0f0 };
                }
                m.b1c = m.b14;
            }
            let m = self.me(p);
            if m.fba0 != 4 {
                m.fbd0 = 0;
            }
            (m.fba8, m.fb90) = (1, 1);
        }
    }

    /// 0x2B62DC: a blow into a danger zone's wall: [64FBB0] 1, the place it falls from (0x2BBFC0); its way +0x14 off
    /// the wall's (turned round unless hit from behind: +0x45 1 / 4 / 6 / 9 / 0xB), at most 0x1555 (0xAAA on stage
    /// 0xC) off [64F0F0], turned back; reaction kind 2 (1 on stages 0xB / 0xC, 8 on 0x29, those with [64FCA8] 1).
    /// With [64FBE0] 1 (a wall throw's) +0x45 is the wall throw record's side ([64FC48], 0x2BF360: 1, else 0) and
    /// +0x14 the wall's way - 0x4000.
    fn zone_hit(&mut self, p: usize, g: &Ground, slot: &mut i8) -> u16 {
        let st = self.f.e2e0;
        self.me(p).fbb0 = 1;
        self.falls_from(p, g);
        if self.s(p).fbe0 == 1 {
            self.wall_side(p);
            let m = self.me(p);
            m.b14 = m.fc18.wrapping_sub(0x4000);
        }
        let behind = matches!(self.s(p).b45, 1 | 4 | 6 | 9 | 0xB);
        let m = self.me(p);
        if m.fbe0 != 1 && !behind {
            m.b14 = m.b14.wrapping_add(0x8000);
        }
        let lim: i32 = if st == 0xC { 0xAAA } else { 0x1555 };
        let off = (m.b14.wrapping_sub(m.f0f0).wrapping_add(0x8000) & 0xFFFF) as i32 - 0x8000;
        if lim < off {
            m.b14 = m.f0f0.wrapping_add(lim as u32);
        } else if off < -lim {
            m.b14 = m.f0f0.wrapping_sub(lim as u32);
        }
        if !behind {
            m.b14 = m.b14.wrapping_add(0x8000);
        }
        if matches!(st, 0xB | 0xC | 0x29) {
            m.fca8 = 1;
        }
        if matches!(st, 0xC | 0x29) {
            *slot = p as i8;
        }
        self.wall_reaction(
            p,
            match st {
                0xB | 0xC => 1,
                0x29 => 8,
                _ => 2,
            },
        )
    }

    /// 0x2BBFC0: the first side to fall ([64FBEA] -1) sets the place it falls from (0x5AE740): its place on its floor
    /// (0x2A02F0), moved to 0.5 off the nearest wall (0x307D18 = 0x306090 mode 3) when there is one; [64FBEA] = `p`.
    fn falls_from(&mut self, p: usize, g: &Ground) {
        if self.f.fbea != -1 {
            return;
        }
        let s = self.s(p);
        let mut at = [s.pos[0], self.floor(p, g), s.pos[2]];
        let w = g.nearest(at[0], at[2], 3);
        if w.kind >= 8 {
            let d = w.dist - 0.5;
            at[0] -= d * sin16(w.angle as i32);
            at[2] -= d * cos16(w.angle as i32);
        }
        (self.f.x740, self.f.fbea) = (at, p as i8);
    }

    /// 0x2BA4F8: the wall reaction of `kind` (0x5A7D30: front, behind, lifted front, lifted behind).
    fn wall_reaction(&self, p: usize, kind: usize) -> u16 {
        let s = self.s(p);
        self.wall_reaction_for(kind, s.b45, s.b36)
    }

    pub(super) fn wall_reaction_for(&self, kind: usize, b45: u8, b36: u8) -> u16 {
        const WALL: [[u16; 4]; 9] = [
            [0x227, 0x228, 0x235, 0x236],
            [0x20E, 0x20F, 0x210, 0x211],
            [0x180, 0x181, 0x16A, 0x16B],
            [0x216, 0x217, 0x219, 0x21A],
            [0x218, 0x217, 0x219, 0x21A],
            [0x237, 0x238, 0x239, 0x23A],
            [0x251, 0x251, 0x252, 0x252],
            [0x24D, 0x24E, 0x24F, 0x250],
            [0x212, 0x213, 0x214, 0x215],
        ];
        let behind = matches!(b45, 1 | 4 | 6 | 9 | 0xB);
        WALL.get(kind).map_or(NONE, |r| r[2 * usize::from(b36 == 1) + usize::from(behind)])
    }

    /// 0x2BBDC0: whether a wall of `kind` breaks on this stage (the walls 0xC / 0xD / 0x18 but on stages 0xC, 0x29,
    /// 0x13 and 0x15's 0xD where some stages keep them; 0x10 / 0x11 on stages 0xA / 0xB; never 0x14 / 0x15; all others).
    fn breaks(&self, kind: u8) -> bool {
        let st = self.f.e2e0;
        match kind {
            0xC | 0xD | 0x18 => {
                if matches!(st, 0x12 | 0x25) {
                    return false;
                }
                let kept = matches!(st, 0xA..=0xC | 0xF | 1 | 0x22 | 0x10 | 0x1A | 0x23 | 8 | 0x15 | 0x28 | 0x29) || st == 0x13 && self.f.e32d == 0;
                !kept || matches!(st, 0xC | 0x29 | 0x13) || st == 0x15 && kind == 0xD
            }
            0x10 | 0x11 => matches!(st, 0xA | 0xB),
            0x14 | 0x15 => false,
            _ => true,
        }
    }

    /// 0x2BD690: the stages whose walls hold a thrown fighter: 13 and 42, 41 with [64FC28] 0x18.
    pub(super) fn stage_holds(&self, p: usize) -> bool {
        match self.f.e2e0 {
            0xD | 0x2A => true,
            0x29 => self.s(p).fc28 == 0x18,
            _ => false,
        }
    }

    /// 0x2A0EC8: `p` stepping (2 / 3) within 0.6 ([64B4E0]) of the foe (0.25 once against a wall), the foe not getting
    /// up (0x2C1658), [64FBB0] of the foe not 1, `p` not turned away (0x2C05E0): a wall a unit along its way (half
    /// width 0x2000, mode 1) behind the foe pushes it back by what is left of 0.6.
    fn backed(&mut self, p: usize, dist: &mut f32, ang: &mut u32, g: &Ground) {
        let (me, foe) = (self.s(p), self.s(p ^ 1));
        let (dx, dz) = (foe.pos[0] - me.pos[0], foe.pos[2] - me.pos[2]);
        let d = (dx * dx + dz * dz).sqrt();
        if !(d < 0.6) || !matches!(me.state, 2 | 3) || (me.sk.nudged != 0 && !(d < 0.25)) {
            return;
        }
        if foe.fbb0 == 1 || self.foe_rising(p) || self.turned(p) {
            return;
        }
        let w = g.ray((1.0, 0x2000, 0), foe.pos[0], foe.pos[2], self.yaw(p).wrapping_add(0x4000), 1);
        if w.kind >= 8 {
            (*ang, *dist) = (w.angle, 0.6 - d);
            self.me(p).sk.nudged = 1;
        }
    }
}

/// Stage 41, 0x3680F8. Eight short posts between two rows of tall columns.
const COLUMNS_41: [[f32; 2]; 18] = [
    [-8.75, -7.5],
    [-8.75, -2.5],
    [-8.75, 2.5],
    [-8.75, 7.5],
    [8.75, -7.5],
    [8.75, -2.5],
    [8.75, 2.5],
    [8.75, 7.5],
    [-16., 7.],
    [-16., 2.],
    [-16., -3.],
    [-16., -8.],
    [-5., 15.],
    [5., 15.],
    [16., 2.],
    [16., -3.],
    [16., 7.],
    [16., -8.],
];

/// 0x306940 selects the first object within two metres of the root.
fn column41([x, _, z]: [f32; 3]) -> Option<usize> {
    COLUMNS_41.iter().position(|&[cx, cz]| (cx - x) * (cx - x) + (cz - z) * (cz - z) < 4.0)
}

/// 0x306A10 measures penetration at the body point. 0x307D58 takes
/// the push direction from the root, so all points push the same way.
fn column_hit(i: usize, root: [f32; 3], [x, y, z]: [f32; 3]) -> Option<Wall> {
    let (radius, height, kind) = if i < 8 { (0.5, 2.7, 0x18) } else { (0.4, 10., 0xB) };
    if y > height {
        return None;
    }
    let [cx, cz] = COLUMNS_41[i];
    let (dx, dz) = (cx - x, cz - z);
    let (u, v) = (dx / radius, dz / radius);
    let d = u * u + v * v;
    if d >= 1.0 {
        return None;
    }
    let r = d.sqrt();
    let dist = if r == 0.0 {
        radius
    } else {
        let (a, b) = (dx * (1.0 - r) / r, dz * (1.0 - r) / r);
        (a * a + b * b).sqrt()
    };
    Some(Wall { kind, angle: atan2(cx - root[0], cz - root[2]).into(), dist, off: 0 })
}

// 0x2BC6D8. The four openings have different centres (0x5A7B20)
// but share a piecewise-linear rim profile (0x5A7B60).
fn curved_wall([x, y, z]: [f32; 3]) -> Option<Wall> {
    let (angle, across, height, depth) = if z > 8.0 {
        (0, x, y - 2.89275, 8.3725 - z)
    } else if x > 8.0 {
        (0x4000, z, y - 2.89275, 8.5725 - x)
    } else if z < -8.0 {
        (0x8000, x, y - 2.78025, z + 8.391)
    } else if x < -8.0 {
        (0xC000, z, y - 2.78025, x + 8.591)
    } else {
        return None;
    };
    if across.abs() >= 2.72253 {
        return None;
    }
    let h = height - 1.0;
    let r = (across * across + h * h).sqrt();
    let rim = if r < 2.46164 {
        0.0
    } else if r < 2.53984 {
        0.16953_f32 / (2.53984_f32 - 2.46164) * (r - 2.46164)
    } else if r < 2.72253 {
        (0.29584_f32 - 0.16953) / (2.72253_f32 - 2.53984) * (r - 2.53984) + 0.16953
    } else {
        0.29584
    };
    (depth < rim).then_some(Wall { kind: 12, angle, dist: rim - depth, off: 0 })
}

/// 0x2B6CF4 picks a window by the falling side's dominant axis.
/// 0x2B6F90 rotates both fighters, their velocities, the fall origin
/// and the camera into the lower hall's coordinate system.
fn through_window(f: &mut doa2::commands::Fight, p: usize) {
    let [x, _, z] = f.sides[p].pos;
    let (slot, ox, oz) = if x < -z {
        if z < x {
            (0, 0., -25.)
        } else {
            (2, -25., 0.)
        }
    } else if x < z {
        (1, 0., 25.)
    } else {
        (3, 25., 0.)
    };
    let turn = u32::from(FALL_ROWS[9 + slot].0);
    let (sn, cs) = (sin16(-(turn as i32)), cos16(-(turn as i32)));
    let rotate = |[x, y, z]: [f32; 3]| [x * cs + z * sn, y, -x * sn + z * cs];
    let point = |[x, y, z]: [f32; 3]| rotate([x - ox, y + 15.6, z - oz]);
    for s in &mut f.sides {
        s.pos = point(s.pos);
        s.place = s.place.map(point);
        s.kept = point(s.kept);
        s.vel = rotate(s.vel);
        s.f490 += 15.6;
        for a in [&mut s.b14, &mut s.b18, &mut s.b1c] {
            *a = a.wrapping_sub(turn) & 0xffff;
        }
    }
    f.x740 = point(f.x740);
    let k = &mut f.cam;
    k.cur.eye = point(k.e480);
    let look = rotate(std::array::from_fn(|i| k.e490[i] - k.e480[i]));
    k.cur.target = std::array::from_fn(|i| k.cur.eye[i] + look[i]);
    k.cur.angles(1);
    (f.e2e0, f.e34e, f.e313, f.e32d, f.fbba) = (13, 1, slot as u8, 0, 0);
    for s in &mut f.sides {
        s.face = 0;
    }
    doa2::camera::sway_set_up(f);
    // 0x32FC30: two sets of 21 pieces of glass, two or four float
    // offsets and two angles per piece. Their draws are still missing.
    for group in [4, 2] {
        for _ in 0..21 {
            for _ in 0..group {
                f.rng_f();
            }
            f.rand();
            f.rand();
        }
    }
}

fn radial_wall(x: f32, z: f32, radius: f32) -> Option<(f32, f32, f32)> {
    let dist = (x * x + z * z).sqrt();
    (dist > radius).then_some((x, z, dist - radius))
}

fn box_wall(x: f32, z: f32, xs: [f32; 2], zs: [f32; 2]) -> Option<(f32, f32, f32)> {
    let dx = x - x.clamp(xs[0], xs[1]);
    let dz = z - z.clamp(zs[0], zs[1]);
    (dx != 0.0 || dz != 0.0).then_some((dx, dz, (dx * dx + dz * dz).sqrt()))
}

#[test]
fn each_window_leads_into_the_lower_hall() {
    use crate::dead_or_alive::doa2::commands::Fight;
    for (slot, at) in [[0., 1., -9.], [0., 1., 9.], [-9., 1., 0.], [9., 1., 0.]].into_iter().enumerate() {
        let mut f = Fight { e2e0: 12, ..Default::default() };
        for s in &mut f.sides {
            s.pos = at;
            s.place = [at; 2];
            s.vel = [at[0], -0.1, at[2]];
        }
        through_window(&mut f, 0);
        assert_eq!((f.e2e0, f.e34e, f.e313), (13, 1, slot as u8));
        for s in f.sides {
            assert_eq!(s.place, [s.pos; 2]);
            assert!(s.pos[0].abs() < 0.00001 && (s.pos[2] - 16.).abs() < 0.00001);
            assert!((s.pos[1] - 16.6).abs() < 0.00001);
            assert!((s.vel[2] + 9.).abs() < 0.00001);
            assert_eq!(s.vel[1], -0.1);
        }
    }
}

#[test]
fn columns_check_the_limb_height_and_push_along_the_root_bearing() {
    let [x, z] = COLUMNS_41[0];
    let root = [x, 0.0, z - 1.0];
    assert_eq!(column41(root), Some(0));
    assert_eq!(column41([x, 0.0, z - 2.0]), None);
    let hit = column_hit(0, root, [x + 0.25, 2.7, z]).unwrap();
    assert_eq!((hit.kind, hit.dist, hit.angle), (0x18, 0.25, 0));
    assert!(column_hit(0, root, [x, 2.701, z]).is_none());
    assert!(column_hit(0, root, [x + 0.5, 0., z]).is_none());
}

#[test]
fn curved_rims_have_an_open_centre_and_four_different_planes() {
    assert!(curved_wall([0., 3.89275, 8.3]).is_none());
    assert!(curved_wall([2.6, 3.89275, 8.3]).is_some());
    for (v, a) in [([0., 3.89275, 8.5], 0), ([8.7, 3.89275, 0.], 0x4000), ([0., 3.78025, -8.5], 0x8000), ([-8.7, 3.78025, 0.], 0xc000)] {
        let hit = curved_wall(v).unwrap();
        assert_eq!((hit.kind, hit.angle), (12, a));
        assert!(hit.dist > 0.1 && hit.dist < 0.13);
    }
}

#[test]
fn special_walls_measure_only_the_penetration() {
    assert_eq!(radial_wall(3.0, 4.0, 5.0), None);
    assert_eq!(radial_wall(3.0, 4.0, 4.0), Some((3.0, 4.0, 1.0)));
    assert_eq!(box_wall(4.5, -7.0, [-4.5, 4.5], [-7.0, 7.0]), None);
    assert_eq!(box_wall(7.5, -11.0, [-4.5, 4.5], [-7.0, 7.0]), Some((3.0, -4.0, 5.0)));
}
