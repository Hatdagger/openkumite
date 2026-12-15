//! The skeleton task (SLUS_200.71 0x2995E8, per player each frame after the motion task): a position jump drawn out,
//! the body's matrix from the position and yaw, the limbs' ends through it set on the ground's slope (0x299A80), the
//! pelvis, chest and head bones from the pose (0x299E48), the feet's tilt, the limbs' roots, their bones by two-bone
//! IK (0x29CED8), and the body's hit shape 15 (0x292440). Read op by op from the executable (doa2core RE.md "Session
//! 10"); the VU0 maths as crate::dead_or_alive::doa2::vmath.

use super::chooser::{Common, Fighter};
use super::commands::Fight;
use super::ground::Ground;
use super::vmath::{acos, atan2, cos16, div, normalize, sin16, Mat};
use crate::dead_or_alive::doa2;

/// A player's skeleton: what 0x2995E8 builds and keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    /// [64F1B0 + 4p] the yaw the body is drawn at, [64F1B8 + 4p] the one kept while a motion turns it
    pub yaw: i32,
    pub kept_yaw: i32,
    /// [64F118 + p] (the feet tilt the body: +0x4B == 1 and not state 0xA unless [64F100] == 1), [64F158 + 4p] the
    /// tilt and [64F15A + 4p] its heading
    pub f118: i8,
    pub tilt: i16,
    pub tilt_at: i16,
    /// [64F348 + p] (1: the hit shapes mirrored)
    pub mirror: u8,
    /// 0x52FE20 + 0x1Cp: a position jump drawn out (x, z where it was, the step, what is left; its frames +0x18 and
    /// mode +0x1A are crate::dead_or_alive::doa2::script::Script's x2fe38 / x2fe3a) and +0x19 the frame
    pub shift: [f32; 6],
    pub shift_k: u8,
    /// 0x52FEC4 + 16p: the root's height step (0x52FEA4) kept
    pub rise: f32,
    /// 0x48C3E0 + 0x40p the body's matrix, 0x48C4E0 + 0x5C0p the 23 bones (0 chest, 1 head, 2 pelvis; the limbs' in
    /// `LIMB_BONES`)
    pub root: Mat,
    pub bones: [Mat; 23],
    /// 0x530D50 + 0x200p: the limbs (right arm, left arm, right leg, left leg)
    pub limbs: [Limb; 4],
    /// 0x531150 + 16p / 0x531170 + 16p: the pelvis's z and y axes (0x2921B8)
    pub fwd: [f32; 4],
    pub up: [f32; 4],
    /// the hit shapes 0x292440 puts: spheres 0x48B360 + 0x100p (x, y, z, w) with radii 0x48B560 + 0x40p, capsules
    /// 0x48B7B0 + 0x200p (two ends) with radii 0x48BBB0 + 0x40p
    pub spheres: [[f32; 4]; 16],
    pub radius: [f32; 16],
    pub capsules: [[[f32; 4]; 2]; 16],
    pub cap_radius: [f32; 16],
    /// 0x52FC90 + 0x60p: the head's look
    pub look: Look,
    /// s8 [64F0E0 + p] (non-zero: 0x291F58 moves the player, its bones and axes by 0x52FDF0 + 16p `nudge` once)
    pub nudged: i8,
    pub nudge: [f32; 3],
    /// 0x48F2E0 + 0x110p the bones 0..14's places (the tilt's side compares the pelvis's z axis's y with 2's y), 0x48BE90 + 0x1E0p each (this frame's, the one before), f32
    /// [48F720 + 4p] the scale [64F2C8] as drawn
    pub joints: [[f32; 4]; 15],
    pub joints_was: [[[f32; 4]; 2]; 15],
    pub scale: f32,
    /// the attack spheres 0x292360 puts (while +0x39 == 1): 0x48BC30 + 0xF0p with radii 0x48BE10 + 0x3Cp
    pub hits: [[f32; 4]; 15],
    pub hit_radius: [f32; 15],
}

/// The head's look record (0x60 bytes): the point looked at (+0), its distance (+0x10, at least 1), the eyes' height
/// (+0x14), the move's look program (op 0x5A, 0x296A00: +0x18 the points (`on`: non-zero), +0x1C where it is (an
/// offset in the fighter's look_code), the point it looks from and to (+0x20 / +0x28: a matrix (`src` .0: none, the
/// root, bones 0, 1, 2, the camera's) and a point (.1: an index in look_points; None: the record's own)), +0x44 the
/// time and +0x48 the frames of the step, +0x4C the move it is for), the angles +0x30.. (`ang`: the head's x2, z, x, y
/// (+0x30..+0x36), the chest's x, y (+0x38, +0x3A), the eyes' x, y (+0x3C, +0x3E; +0x40, +0x42)), the kind (+0x4E,
/// 0x295DA0), the side turned to (+0x4F: 1 / 2), +0x50 (1: held at a limit).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub target: [f32; 3],
    pub dist: f32,
    pub height: f32,
    pub on: bool,
    pub pc: Option<u16>,
    pub src: [(u8, Option<u16>); 2],
    pub time: f32,
    pub dur: f32,
    pub h4c: u16,
    pub ang: [u16; 10],
    pub kind: i8,
    pub side: i8,
    pub held: u8,
}

/// A limb's IK record (0x80 bytes): the end's distance from the root (+4) and its square (+8), the two bones' lengths
/// (+0xC, +0x10), the reach (+0x14) and its square (+0x18), the lengths' squares (+0x1C, +0x20), the root (+0x30),
/// the reference skeleton's root turned with the body (+0x40), the end (+0x50) and the hinge's direction (+0x70).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limb {
    pub len: f32,
    pub len2: f32,
    pub upper: f32,
    pub lower: f32,
    pub reach: f32,
    pub reach2: f32,
    pub upper2: f32,
    pub lower2: f32,
    pub root: [f32; 4],
    pub fix: [f32; 4],
    pub end: [f32; 4],
    pub dir: [f32; 4],
}

/// 0x531B40: per limb its bones (upper, end, -, lower).
const LIMB_BONES: [[usize; 4]; 4] = [[14, 11, 6, 10], [8, 5, 4, 4], [12, 9, 5, 13], [6, 3, 3, 7]];
/// per limb the bone offset its root is at (0x299E48: +0xE0, +0x80, +0xC0, +0x60) and the bone it hangs from
const LIMB_ROOTS: [(usize, usize); 4] = [(14, 0), (8, 0), (12, 2), (6, 2)];
/// 0x52ED30, 0x52ECD0, 0x52ED10, 0x52ECB0: the reference skeleton's shoulders and hips
const REFERENCE_ROOTS: [[u32; 3]; 4] = [[0xBE1D_B22D, 0x3E87_AE14, 0], [0x3E1D_B22D, 0x3E87_AE14, 0], [0xBD9B_DA51, 0xBC89_A027, 0xBCD2_88CE], [0x3D9B_DA51, 0xBC89_A027, 0xBCD2_88CE]];

/// 0x295BB8 (the end of the motion task's prep 0x29A7F0): unless [64E452], each player looks at 0.1 ([64B440]) above
/// the foe's head bone.
pub fn targets(f: &mut Fight) {
    if f.e452 != 0 {
        return;
    }
    for p in 0..2 {
        let [x, y, z, _] = f.sides[p ^ 1].sk.bones[1].apply([0.0, f32::from_bits(0x3DCC_CCCD), 0.0], 1.0);
        f.sides[p].sk.look.target = [x, y, z];
    }
}

/// 0x299410: player `p`'s drawn yaw (+0x14 a quarter on, or the kept one while [64F2F8] with [64F0D8]), then its
/// position: the motion's root step x / z (0x52FEA0) turned by the motion's yaw [64F1A8]; while [64F140], 1.3
/// ([64B484]) from the foe at angle [64F148].
pub fn place(f: &mut Fight, p: usize) {
    let (e452, e4e1, foe) = (f.e452, f.e4e1, f.sides[p ^ 1].pos);
    let s = &mut f.sides[p];
    if (s.sc.f2f8 == 0 || s.sc.f0d8 as i8 == 0) && e452 == 0 && e4e1 != 3 {
        s.sk.kept_yaw = (s.b14.wrapping_add(0x4000) & 0xFFFF) as i32;
    }
    s.sk.yaw = s.sk.kept_yaw;
    if e4e1 == 3 || e452 != 0 {
        return;
    }
    let a = (s.sc.f1a8.wrapping_add(0x4000) & 0xFFFF) as i32;
    let (sn, cs, d) = (-sin16(a), cos16(a), s.mp.delta);
    s.pos[2] += d[2] * cs + d[0] * sn;
    s.pos[0] += d[0] * cs - d[2] * sn;
    if s.sc.f140 != 0 {
        let (r, at) = (f32::from_bits(0x3FA6_6666), i32::from(s.sc.f148));
        s.pos[0] = foe[0] - cos16(at) * r;
        s.pos[2] = foe[2] + sin16(at) * r;
    }
}

/// 0x2995E8: player `p`'s skeleton for the frame on ground `g`.
pub fn frame(f: &mut Fight, d: [&Fighter; 2], c: &Common, g: &Ground, p: usize) {
    if f.e4e1 != 3 {
        if f.e4df != 0 {
            if f.e452 == 0 {
                shift(f, p);
            }
            let s = &f.sides[p];
            let t = &mut f.trails[p];
            if t.b12 == 2 {
                t.b12 = 3;
            } else if t.b12 == 3 {
                t.w[0] = (f32::from_bits(t.w[0]) - s.mp.delta[0]).to_bits();
                t.w[2] = (f32::from_bits(t.w[2]) - s.mp.delta[2]).to_bits();
                t.h10 = t.h10.wrapping_add(1);
            }
        }
        let s = &mut f.sides[p];
        (s.mp.delta[0], s.mp.delta[2], s.sk.rise) = (0.0, 0.0, s.mp.delta[1]);
    }
    let s = &mut f.sides[p];
    let mut m = Mat::IDENTITY;
    m.translate(s.pos);
    m.rot_y(s.sk.yaw);
    if f.e4e1 == 3 {
        // 0x299D88: the hinges' directions only, unturned
        let pose = s.mp.poses[usize::from(s.mp.cur)];
        for (l, pl) in s.sk.limbs.iter_mut().zip(pose.limbs) {
            let [x, y, z] = hinge(pl.hinge);
            (l.dir[0], l.dir[1], l.dir[2]) = (x, y, z);
        }
    } else {
        ends(f, g, p, &m);
    }
    let (e452, s) = (f.e452, &mut f.sides[p]);
    m.translate([0.0, s.mp.delta[1], 0.0]);
    let sc = &mut s.sc;
    if sc.f2c0 != 0 {
        m.scale([sc.f2c8, 1.0, sc.f2c8]);
        if e452 == 0 {
            sc.f2c8 += sc.f2d0;
            if 1.0 < sc.f2c8 {
                (sc.f2c8, sc.f2c0, sc.f2d0) = (1.0, 0, 0.0);
            }
            if sc.f2c8 < 0.0 {
                (sc.f2d0, sc.f2c0, sc.f2c8) = (0.0, 1, 0.0);
            }
        }
    }
    s.sk.root = m;
    bones(f, d[p], c, g, p, m);
    if (1..=2).contains(&f.e4df) && f.e4e1 != 5 && f.e4e1 != 3 {
        let sk = &f.sides[p].sk;
        let mut m = sk.root;
        if sk.f118 != 0 {
            m.rot_x(if 0.0 < sk.fwd[1] - sk.joints[2][1] { sk.tilt.into() } else { -i32::from(sk.tilt) });
        }
        hit_shape(f, d[p], p, 15, 15, &m);
    }
}

/// The jump of 0x52FE20 (mode 1 starts it: the player goes back to where it was, [64E570] / [64E574] added to that,
/// and covers what is left in +0x18 frames, a share of it each frame).
fn shift(f: &mut Fight, p: usize) {
    let (e570, e574) = (f.e570, f.e574);
    let s = &mut f.sides[p];
    let (n, mode) = (s.sc.x2fe38, s.sc.x2fe3a);
    let (pos, sh) = (&mut s.pos, &mut s.sk.shift);
    if mode == 0 || n == 0 {
        (sh[1], sh[0], sh[3], sh[2]) = (pos[2], pos[0], 0.0, 0.0);
        return;
    }
    if mode == 1 {
        if e570 != 0.0 {
            sh[0] += e570;
        }
        if e574 != 0.0 {
            sh[1] += e574;
        }
        let (x, z) = (pos[0], pos[2]);
        let (dx, dz) = (x - sh[0], z - sh[1]);
        (sh[0], sh[1], s.sk.shift_k) = (x, z, 1);
        (pos[0], pos[2], sh[4], sh[5]) = (x - dx, z - dz, dx, dz);
    }
    s.sc.x2fe3a = mode.wrapping_add(1);
    let (k, n) = (f32::from(s.sk.shift_k), f32::from(n));
    let (dz, dx) = (sh[5] * k / n, sh[4] * k / n);
    pos[2] += dz;
    pos[0] += dx;
    (sh[3], sh[2]) = (dz, dx);
    sh[4] -= dx;
    sh[5] -= dz;
    if s.sk.shift_k < s.sc.x2fe38 {
        s.sk.shift_k += 1;
    } else {
        s.sc.x2fe3a = 0;
    }
}

/// A hinge (elevation, azimuth) as a direction.
fn hinge(h: [i32; 2]) -> [f32; 3] {
    let ce = cos16(h[0]);
    [ce * sin16(h[1]), -sin16(h[0]), ce * cos16(h[1])]
}

/// 0x299A80: the limbs' ends and hinge directions through the body's matrix `m`, then set on the ground's slope
/// (the legs' ends' heights about the body's; not when [64FBB0] is 1, nor with [64E312] 1 and [64FBB0] 0; in state 9
/// lying on the floor the ends kept 0.1 above it).
fn ends(f: &mut Fight, g: &Ground, p: usize, m: &Mat) {
    let (e312, e4e1) = (f.e312, f.e4e1);
    let story = e4e1 == 4 && story_hold(f, p);
    let s = &mut f.sides[p];
    let pose = s.mp.poses[usize::from(s.mp.cur)];
    for (l, pl) in s.sk.limbs.iter_mut().zip(pose.limbs) {
        l.end = m.apply(pl.pos, 1.0);
        l.dir = m.apply(hinge(pl.hinge), 0.0);
    }
    let ls = &mut s.sk.limbs;
    if s.fbb0 != 1 && (e312 != 1 || s.fbb0 != 0) {
        let h = g.height(s.pos[0], s.pos[2]);
        let (x2, z2) = (ls[2].end[0], ls[2].end[2]);
        let d2 = g.height(x2, z2) - h;
        let (x3, z3) = (ls[3].end[0], ls[3].end[2]);
        let d3 = g.height(x3, z3) - h;
        let (dx, dz) = (x2 - x3, z2 - z3);
        let n = dx * dx + dz * dz;
        let (dz, dx) = (div(dz, n), div(dx, n));
        let d = d2 - d3;
        // (0x2C76E8 in the story: only the legs)
        for l in &mut ls[if story { 2 } else { 0 }..] {
            let t = dx * (l.end[0] - x3) + dz * (l.end[2] - z3);
            l.end[1] += d * t + d3;
        }
    }
    if s.state == 9 && s.b4b != 0 && s.b46 != 0 && s.fbb0 != 1 {
        for l in ls.iter_mut() {
            // [64B488]
            let h = g.height(l.end[0], l.end[2]) + f32::from_bits(0x3DCC_CCCD);
            if l.end[1] < h {
                l.end[1] = h;
            }
        }
    }
}

/// 0x2C76E8: state 0xD with [64FCF0 + p] 1 and the action [64FD00 + 2p].
pub(super) fn story_hold(f: &Fight, p: usize) -> bool {
    let s = &f.sides[p];
    s.state == 0xD && s.fcf0 == 1 && s.action == s.fd00
}

/// 0x299E48: the pelvis (pose rotation C) and chest (A, at the bone offset 0) bones, the head (0x295A90), the tilt of
/// the feet's ground, the limbs' roots (with the reference skeleton's turned along when a move's first frame turned
/// the body, [64F110]), then the limbs' bones (0x29CED8).
fn bones(f: &mut Fight, d: &Fighter, c: &Common, g: &Ground, p: usize, mut m: Mat) {
    let (e4e1, e452) = (f.e4e1, f.e452);
    let s = &mut f.sides[p];
    let off = c.bones.get(usize::from(s.chr)).copied().unwrap_or_default();
    let cur = usize::from(s.mp.cur);
    let rot = s.mp.poses[cur].rot;
    m.rot_z(rot[2][2]);
    m.rot_y(rot[2][1]);
    m.rot_x(rot[2][0]);
    s.sk.bones[2] = m;
    // 0x2921B8
    (s.sk.fwd, s.sk.up) = (m.apply([0.0, 0.0, 1.0], 1.0), m.apply([0.0, 1.0, 0.0], 1.0));
    m.translate(off[0]);
    m.rot_z(rot[0][2]);
    m.rot_y(rot[0][1]);
    m.rot_x(rot[0][0]);
    s.sk.bones[0] = m;
    m.translate(off[1]);
    head(f, d, c, p, m);
    let s = &mut f.sides[p];
    let tilts = if e4e1 == 3 {
        s.sk.f118
    } else {
        s.sk.f118 = i8::from(s.b4b == 1 && (s.state != 0xA || s.sc.f100 == 1));
        s.sk.f118
    };
    if tilts != 0 {
        tilt(s, g);
    }
    let pose = &mut s.mp.poses[cur];
    let turn = e4e1 != 3 && e452 == 0 && s.sc.f110 as i8 != 0 && s.sc.f1a0 == 0 && pose.frame > 0;
    let (sn, cs) = if turn {
        s.sc.f110 = 1;
        pose.frame = 0;
        (sin16(s.sk.yaw & 0xFFFF), cos16(s.sk.yaw & 0xFFFF))
    } else {
        (0.0, 0.0)
    };
    for (k, &(at, bone)) in LIMB_ROOTS.iter().enumerate() {
        let m = s.sk.bones[bone];
        let l = &mut s.sk.limbs[k];
        l.root = m.apply(off[at], 1.0);
        if turn {
            l.fix = m.apply(REFERENCE_ROOTS[k].map(f32::from_bits), 1.0);
            let (dx, dz) = (l.root[0] - l.fix[0], l.root[2] - l.fix[2]);
            l.end[0] += dx;
            l.end[2] += dz;
            let pl = &mut pose.limbs[k];
            pl.pos[2] += dz * cs + dx * sn;
            pl.pos[0] += dx * cs - dz * sn;
        }
    }
    ik(f, g, p);
}

/// 0x295A90: the head (bone 1) on the chest's matrix `m` moved to the neck, by the look's kind (0x295DA0): fixed angles
/// (-1, 0x296080), the pose's (0 / 2, 0x296130) or turned to the point (1 / 3, 0x296308; 5 counts as 0, 4 as 3); then
/// the eyes (0x297010).
fn head(f: &mut Fight, d: &Fighter, c: &Common, p: usize, mut m: Mat) {
    let kind = look_kind(f, p);
    let s = &mut f.sides[p];
    let k = if kind == -1 {
        m.0[..3].copy_from_slice(&Mat::IDENTITY.0[..3]);
        if s.sc.f2c0 != 0 {
            m.scale([s.sc.f2c8, 1.0, s.sc.f2c8]);
        }
        let a = s.sk.look.ang.map(|a| i32::from(a as i16));
        m.rot_y(a[3]);
        m.rot_x(a[2]);
        m.rot_z(a[1]);
        m.rot_x(a[0]);
        s.sk.bones[1] = m;
        i32::from(s.sk.look.kind)
    } else {
        s.sk.look.kind = kind as i8;
        let k = match kind {
            5 => 0,
            4 => 3,
            k => k,
        };
        if k == 1 || k == 3 {
            look_at(f, c, p, m);
        } else {
            follow(s, m);
        }
        k
    };
    eyes(f, d, c, p, k);
}

/// 0x295DA0: the look's kind: -1 at the K.O. ([64E4E1] 3) or paused; 0 (none) unless the fight is on ([64E4DF] 1 / 2,
/// [64F0D1] >= 4); 4 / 5 in the fight's intro ([64E4E1] 0 with [64E308]: 5 in the modes 9, 0xD, 0xF, 0x12); else 3 (look
/// at the foe) in neutral and the steps, the ducks 0xC6..0xC9, some moves, 2 (the pose's) otherwise; [64F398] 1 / 4
/// force 3 / 0; +0x50 set by some.
fn look_kind(f: &mut Fight, p: usize) -> i32 {
    let (e4e1, e452, e4df, ef60, ef62, e35b, f0d1, e308, e2e2) = (f.e4e1, f.e452, f.e4df, f.ef60, f.ef62, f.e35b, f.f0d1, f.e308, f.e2e2);
    let s = &mut f.sides[p];
    let lk = &mut s.sk.look;
    if e4e1 == 3 {
        return -1;
    }
    if lk.kind == -1 {
        return 0;
    }
    if e452 != 0 {
        return -1;
    }
    if !(1..=2).contains(&e4df) {
        return 0;
    }
    let action = s.action;
    if ef60 != 0 {
        if ef62 != 0 {
            lk.held = 0;
        } else if e35b == 0x2D || e35b == 0x33 {
            return 2;
        } else {
            lk.held = 1;
        }
    } else {
        lk.held = 0;
    }
    if f0d1 < 4 {
        return 0;
    }
    if e4e1 == 0 && e308 != 0 {
        return if [9, 0xD, 0xF, 0x12].contains(&e2e2) { 5 } else { 4 };
    }
    if lk.kind == 5 {
        return 0;
    }
    let mut k = 2;
    match s.state {
        0 => {
            let a = action;
            if a == 0 || a == 0xA || a == 0x14 || (0xC6..0xCA).contains(&a) {
                k = 3;
            } else if a < 0x12 && a != 5 && a != 6 {
                if e4e1 != 4 || a != 0xD {
                    k = 3;
                }
            } else if (s.chr == 0xD && a == 0xE7) || (s.chr == 7 && (0xE4..0xF5).contains(&a) && a != 0xED) {
                k = 3;
            } else if (0x15..0x30).contains(&a) {
                (k, lk.held) = (3, 1);
            }
        }
        0xD => {
            let a = action;
            if (0x12..0x14).contains(&a) || (s.chr == 7 && a == 0xEC && e4e1 != 4) {
                (k, lk.held) = (3, 1);
            } else if s.chr == 7 && (a == 0xF5 || (a == 0xEB && e4e1 != 4)) {
                k = 3;
            } else if e4e1 == 4 {
                k = 0;
            }
        }
        _ => {}
    }
    match s.sc.f398 as i8 {
        1 => k = 3,
        4 => k = 0,
        _ => {}
    }
    if s.sc.f3a0 != 0 {
        lk.held = 1;
    }
    k
}

/// 0x296130: the head at the pose's rotation B; its angles kept (as the chest's), the side it is turned to.
fn follow(s: &mut doa2::commands::Side, mut m: Mat) {
    let rot = s.mp.poses[usize::from(s.mp.cur)].rot[1];
    m.rot_z(rot[2]);
    m.rot_y(rot[1]);
    m.rot_x(rot[0]);
    s.sk.bones[1] = m;
    let b = &m.0;
    let (mut z, mut y) = (i32::from(atan2(b[0][1], b[1][1])), i32::from(atan2(b[2][0], b[2][2])));
    let h = (b[2][0] * b[2][0] + b[2][2] * b[2][2]).abs().sqrt();
    let mut x = i32::from(atan2(-b[2][1], h));
    if b[1][1] < 0.0 {
        (x, y, z) = (0x8000 - x, y + 0x8000, z + 0x8000);
    }
    let lk = &mut s.sk.look;
    let ch = &s.sk.bones[0].0;
    (lk.ang[3], lk.ang[2], lk.ang[1], lk.ang[0]) = (y as u16, x as u16, z as u16, 0);
    (lk.ang[4], lk.ang[5]) = (atan2(-ch[2][1], ch[1][1]), atan2(-ch[0][2], ch[0][0]));
    let d = (y - i32::from(lk.ang[5] as i16)) & 0xFFFF;
    lk.side = 0;
    if ((d - 0x2AAA) as u32) < 0x4001 {
        lk.side = 1;
    }
    if ((d - 0x9555) as u32) < 0x4001 {
        lk.side = 2;
    }
    if (d - 0x6AAA) as u32 > 0x2AAB {
        return;
    }
    lk.side = if s.b3a != 0 { 1 } else { 2 };
}

/// A signed s16 angle of a u16.
fn s16(a: u16) -> i32 {
    i32::from(a as i16)
}

/// Integer division truncating like the game's (x + 2^k - 1 when negative, then shifted).
fn div_pow2(x: i32, k: u32) -> i32 {
    (if x < 0 { x + (1 << k) - 1 } else { x }) >> k
}

/// 0x296308: the head turned to the look's point (from the neck point `m` moves (0, height, 0) to), relative to the
/// chest, kept out of the back (+0x4F: the side it went round), offset and held within the character's limits
/// (0x52FAF8 records: [64E440] mirrors the yaw), a roll and a lean by the yaw; then eased: the pitch an 8th and the yaw
/// a quarter / 8th of the way a frame (capped), the roll a quarter, the lean a half.
fn look_at(f: &mut Fight, c: &Common, p: usize, mut m: Mat) {
    let (ef60, ef62, e35b) = (f.ef60, f.ef62, f.e35b);
    let s = &mut f.sides[p];
    let head = c.head.get(usize::from(s.chr)).copied().unwrap_or_default();
    let lim = if ef60 != 0 && ef62 == 0 && e35b == 0x28 {
        c.look_limits_ef60
    } else if s.chr == 7 && ((s.state == 0 && (0xE4..0xF2).contains(&s.action) && s.action != 0xED) || (s.state == 0xD && s.action == 0xF5)) {
        head.limits[2]
    } else {
        head.limits[usize::from(s.b34 != 0)]
    }
    .map(|v| v as u16);
    let lk = &mut s.sk.look;
    let pt = m.apply([0.0, lk.height, 0.0], 1.0);
    let (dx, dz) = (lk.target[0] - pt[0], lk.target[2] - pt[2]);
    let h = (dx * dx + dz * dz).abs().sqrt();
    let mut yaw = i32::from(atan2(dx, dz));
    let mut pitch = i32::from(atan2(-(lk.target[1] - pt[1]), h));
    let ch = &s.sk.bones[0].0;
    let (cx, cy) = (i32::from(atan2(-ch[2][1], ch[1][1])), i32::from(atan2(-ch[0][2], ch[0][0])));
    pitch = (pitch - cx) & 0xFFFF;
    yaw = (yaw - cy) & 0xFFFF;
    if ((yaw - 0x6AAA) as u32) < 0x2AAC {
        yaw = match lk.side {
            1 => 0x6AAA,
            2 => 0x9555,
            _ if s.b3a != 0 => {
                lk.side = 1;
                0x6AAA
            }
            _ => {
                lk.side = 2;
                0x9555
            }
        };
    } else if ((yaw - 0x2AAA) as u32) < 0x4001 {
        if lk.side == 2 {
            (lk.side, yaw) = (0, 0);
        } else {
            lk.side = 1;
        }
    } else if ((yaw - 0x9555) as u32) < 0x4001 {
        if lk.side == 1 {
            (lk.side, yaw) = (0, 0);
        } else {
            lk.side = 2;
        }
    } else {
        lk.side = 0;
    }
    let one = s.sc.e440 == 1;
    pitch = (pitch + i32::from(lim[4])) & 0xFFFF;
    yaw = (if one { yaw + i32::from(lim[5]) } else { yaw - i32::from(lim[5]) }) & 0xFFFF;
    if yaw <= 0x7FFF {
        let l = if one { i32::from(lim[2]) } else { 0x10000 - i32::from(lim[3]) };
        if l < yaw {
            (yaw, lk.held) = (l, 1);
        }
    } else {
        let l = if one { i32::from(lim[3]) } else { 0x10000 - i32::from(lim[2]) };
        if yaw < l {
            (yaw, lk.held) = (l, 1);
        }
    }
    if pitch > 0x7FFF {
        if pitch < i32::from(lim[0]) {
            (pitch, lk.held) = (i32::from(lim[0]), 1);
        }
    } else if i32::from(lim[1]) < pitch {
        (pitch, lk.held) = (i32::from(lim[1]), 1);
    }
    let y = if yaw > 0x8000 { yaw - 0x10000 } else { yaw };
    let roll = div_pow2(y.wrapping_mul(s16(lim[7])), 8);
    let lean = div_pow2(y.abs().wrapping_mul(s16(lim[6])), 8);
    let a = &mut lk.ang;
    let (h36, h3a) = (a[3], a[5]);
    match lk.held as i8 {
        0 => {
            pitch = (pitch + cx - s16(a[2])) & 0xFFFF;
            yaw = (yaw + cy - s16(a[3])) & 0xFFFF;
        }
        1 => {
            pitch = (pitch - (s16(a[2]) - s16(a[4]))) & 0xFFFF;
            yaw = (yaw - (s16(a[3]) - s16(h3a))) & 0xFFFF;
        }
        _ => {}
    }
    pitch = if pitch <= 0x7FFF { (pitch >> 3).min(0x2D7 + 1) } else { div_pow2(pitch - 0x10000, 3).max(-0x2D8) };
    yaw = if ((s16(h36) - s16(h3a)) & 0xFFFF) > 0x7FFF {
        if yaw <= 0x7FFF {
            (yaw >> 2).min(0x888)
        } else {
            div_pow2(yaw - 0x10000, 3).max(-0x444)
        }
    } else if yaw <= 0x7FFF {
        (yaw >> 3).min(0x444)
    } else {
        div_pow2(yaw - 0x10000, 2).max(-0x888)
    };
    match lk.held as i8 {
        0 => {
            (pitch, yaw) = ((pitch + s16(a[2])) & 0xFFFF, (yaw + s16(h36)) & 0xFFFF);
            (a[2], a[3]) = (pitch as u16, yaw as u16);
        }
        1 => {
            pitch = (pitch + cx + (s16(a[2]) - s16(a[4]))) & 0xFFFF;
            yaw = (yaw + cy + (s16(h36) - s16(h3a))) & 0xFFFF;
            (a[2], a[3]) = (pitch as u16, yaw as u16);
        }
        _ => {}
    }
    let mut r = (roll - s16(a[1])) & 0xFFFF;
    let mut l = (lean - s16(a[0])) & 0xFFFF;
    r = if r <= 0x7FFF { (r >> 2).min(0x2D8) } else { div_pow2(r - 0x10000, 2).max(-0x2D8) };
    l = if l <= 0x7FFF { (l >> 1).min(0xB6) } else { div_pow2(l - 0x10000, 1).max(-0xB6) };
    r = (r + s16(a[1])) & 0xFFFF;
    l = (l + s16(a[0])) & 0xFFFF;
    (a[4], a[1], a[0], a[5]) = (cx as u16, r as u16, l as u16, cy as u16);
    m.0[..3].copy_from_slice(&Mat::IDENTITY.0[..3]);
    m.rot_y(yaw);
    m.rot_x(pitch);
    m.rot_z(r);
    m.rot_x(l);
    s.sk.bones[1] = m;
}

/// 0x297010: the look's point kept at least 1 away from the head; the eyes (bones 15, 16 at their offsets on the head)
/// turned to it in kinds 2 / 3 (or with a script's look), within the character's eye polygon (the right eye mirrored).
fn eyes(f: &mut Fight, d: &Fighter, c: &Common, p: usize, kind: i32) {
    let (ef60, ef62, ee3b, points, e452, e3cc) = (f.ef60, f.ef62, f.ee3b, f.x4f1b90, f.e452, f.e3cc);
    let s = &mut f.sides[p];
    let chr = usize::from(s.chr);
    let (off, poly) = (c.bones.get(chr).copied().unwrap_or_default(), c.head.get(chr).copied().unwrap_or_default().eyes);
    let lk = &mut s.sk.look;
    let hd = s.sk.bones[1];
    let v = [lk.target[0] - hd.0[3][0], lk.target[1] - hd.0[3][1], lk.target[2] - hd.0[3][2]];
    let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).abs().sqrt();
    if len != 0.0 {
        if 1.0 < len {
            lk.dist = len;
        } else {
            let k = 1.0 / len;
            lk.dist = 1.0;
            lk.target = [hd.0[3][0] + v[0] * k, hd.0[3][1] + v[1] * k, hd.0[3][2] + v[2] * k];
        }
    }
    let mut mode = kind;
    if ef60 != 0 && ef62 == 0 {
        mode &= !2;
        if ee3b & (1 << p) != 0 {
            mode |= 2;
            lk.target = points[p];
        }
    }
    if lk.on {
        mode |= 2;
        if lk.h4c != s.b2c {
            lk.on = false;
        } else if e452 == 0 {
            look_program(s, d, e3cc);
        }
    }
    let mode = mode - 2;
    for (bone, first) in [(15, true), (16, false)] {
        let mut m = hd;
        m.translate(off[bone]);
        s.sk.bones[bone] = m;
        if mode as u32 >= 2 {
            continue;
        }
        let lk = &mut s.sk.look;
        let t = m.0[3];
        let v = hd.transpose().apply([lk.target[0] - t[0], lk.target[1] - t[1], lk.target[2] - t[2]], 0.0);
        let mut yaw = i32::from(atan2(v[0], v[2]));
        let h = (v[0] * v[0] + v[2] * v[2]).abs().sqrt();
        let mut pitch = i32::from(atan2(-v[1], h));
        if yaw > 0x8000 {
            yaw -= 0x10000;
        }
        if pitch > 0x8000 {
            pitch -= 0x10000;
        }
        if !first && s16(lk.ang[7]) < -0x71C && yaw >= 0xE39 {
            yaw = s16(lk.ang[7]);
        }
        let mut t0 = 0x400;
        for e in poly.windows(2) {
            let ([x0, y0], [x1, y1]) = (e[0].map(i32::from), e[1].map(i32::from));
            let (mut dy, mut y) = (y0 - y1, y0);
            let dx = x0 - x1;
            if !first {
                (dy, y) = (-dy, -y);
            }
            let den = div_pow2(dx.wrapping_mul(yaw).wrapping_sub(dy.wrapping_mul(pitch)), 10);
            if den != 0 {
                let t = dx.wrapping_mul(y).wrapping_sub(dy.wrapping_mul(x0)).wrapping_div(den);
                if ((t - 1) as u32) < 0x3FF && t < t0 {
                    t0 = t;
                }
            }
        }
        if ((t0 - 1) as u32) < 0x3FF {
            (pitch, yaw) = (div_pow2(pitch.wrapping_mul(t0), 10), div_pow2(yaw.wrapping_mul(t0), 10));
        }
        let at = if first { 6 } else { 8 };
        (lk.ang[at], lk.ang[at + 1]) = (pitch as u16, yaw as u16);
        let mut m = s.sk.bones[bone];
        m.rot_y(yaw);
        m.rot_x(pitch);
        s.sk.bones[bone] = m;
    }
}

/// 0x296B20 (the move unchanged, 0x296BB8 / 0x296E38): the look program's step: when its frames are up the next point
/// (op 1 n: wait n frames; 0: the end; 0x10 / any: from point; 0x11 n: on to point over n frames; the point 0x80 + k,
/// i: point i on matrix k), the point looked at then (between the two by the time), the time on by [64E3CC].
fn look_program(s: &mut doa2::commands::Side, d: &Fighter, e3cc: f32) {
    let lk = &mut s.sk.look;
    if let Some(mut pc) = lk.pc.filter(|_| lk.dur <= lk.time) {
        (lk.time, lk.dur) = (0.0, 0.0);
        if lk.src[1].1.is_some() {
            lk.src[0] = lk.src[1];
        }
        lk.src[1] = (0, None);
        let at = |i: u16| d.look_code.get(usize::from(i)).copied();
        while lk.dur == 0.0 {
            let Some(op) = at(pc) else {
                // (past the bytes: ended, as no program does)
                (lk.dur, lk.pc) = (1.0, None);
                break;
            };
            let to = match op {
                0 => {
                    (lk.dur, lk.pc) = (1.0, None);
                    break;
                }
                1 => {
                    lk.dur = f32::from(at(pc + 1).unwrap_or(0));
                    pc += 2;
                    lk.pc = Some(pc);
                    continue;
                }
                0x11 => {
                    lk.dur = f32::from(at(pc + 1).unwrap_or(0));
                    pc += 2;
                    1
                }
                _ => {
                    pc += 1;
                    0
                }
            };
            // 0x296D38: (the game reads on with a kind past 0x85; no program has one)
            let (k, i) = (at(pc).unwrap_or(0).wrapping_sub(0x80), at(pc + 1).unwrap_or(0));
            if k < 6 {
                lk.src[to].0 = k;
                pc += 2;
            }
            lk.src[to].1 = Some(u16::from(i));
            lk.pc = Some(pc);
        }
    }
    // 0x296E38 / 0x296F18
    let mirror = s.sc.e440 == -1;
    let bones = &s.sk;
    let point = |(k, i): (u8, Option<u16>), target: [f32; 3]| {
        let v = i.map_or(target, |i| d.look_points.get(usize::from(i)).copied().unwrap_or_default());
        let m = match k {
            1 => bones.root,
            2..=4 => bones.bones[usize::from(k) - 2],
            // shortcut: the camera's matrix 0x48AE20 (kind 5, inverted) is not in the simulation: the point as is
            _ => return v,
        };
        let r = m.apply([if mirror { -v[0] } else { v[0] }, v[1], v[2]], 1.0);
        [r[0], r[1], r[2]]
    };
    let lk = &s.sk.look;
    let a = point(lk.src[0], lk.target);
    let target = if lk.src[1].1.is_some() {
        let b = point(lk.src[1], lk.target);
        let t = lk.time / (lk.dur + 1.0);
        std::array::from_fn(|i| a[i] * (1.0 - t) + b[i] * t)
    } else {
        a
    };
    let lk = &mut s.sk.look;
    lk.target = target;
    if lk.pc.is_some() {
        lk.time += e3cc;
    }
}

/// The tilt of 0x299E48: the ground's heights under the head and the pelvis (their bones' origins) give a tilt about
/// a heading; within [64B48C] / [64B490] of the height between them, faded out past [64B494] / [64B49C] over [64B498]
/// / [64B4A0]; bones 0, 1, 2, 15, 16 turned by it about the pelvis's ground point.
fn tilt(s: &mut doa2::commands::Side, g: &Ground) {
    let sk = &mut s.sk;
    let ([x1, y1, z1, _], [x2, y2, z2, _]) = (sk.bones[1].0[3], sk.bones[2].0[3]);
    let (h1, h2) = (g.height(x1, z1), g.height(x2, z2));
    let (mut t, mut at) = (0, 0);
    if h1 != h2 {
        let (dx, dz) = (x1 - x2, z1 - z2);
        at = i32::from(atan2(dx, dz));
        let (sn, cs) = (sin16(at), cos16(at));
        let (fz, fx) = (dz * cs, dx * sn);
        t = i32::from(atan2(h1 - h2, fx + fz));
        if t > 0x7FFF {
            t -= 0x10000;
        }
        let dy = y1 - y2;
        let k = |b: u32| f32::from_bits(b);
        // [64B48C] 0.3, [64B490] -0.3, [64B494] 0.1 over [64B498] 0.2, [64B49C] -0.1 over [64B4A0] -0.2
        if k(0x3E99_999A) < dy || dy < k(0xBE99_999A) {
            (t, at) = (0, 0);
        } else if k(0x3DCC_CCCD) < dy {
            t = (t as f32 * (-(dy - k(0x3DCC_CCCD)) / k(0x3E4C_CCCE))) as i32;
        } else if dy < k(0xBDCC_CCCD) {
            t = (t as f32 * (-(dy - k(0xBDCC_CCCD)) / k(0xBE4C_CCCE))) as i32;
        }
    }
    (sk.tilt, sk.tilt_at) = (t as i16, at as i16);
    if t == 0 {
        return;
    }
    let mut m = Mat::IDENTITY;
    m.translate([x2, h2, z2]);
    m.rot_y(at);
    m.rot_x(-t);
    m.rot_y(-at);
    m.translate([-x2, -h2, -z2]);
    for b in [0, 1, 2, 15, 16] {
        sk.bones[b] = sk.bones[b].mul(&m);
    }
}

/// 0x29CED8: each limb's bones by two-bone IK: the end pulled in to the reach, the angles at the root and the joint
/// by the law of cosines (negated for the right limbs), the plane by the hinge's direction; the end bone at the end
/// (the legs' turned to the ground's normal), with the body's yaw and the pose's limb rotation.
fn ik(f: &mut Fight, g: &Ground, p: usize) {
    let s = &mut f.sides[p];
    let (yaw, scaled, sx) = (s.sk.yaw, s.sc.f2c0 != 0, s.sc.f2c8);
    let pose = s.mp.poses[usize::from(s.mp.cur)];
    // [64B4AC]
    let eps = f32::from_bits(0x3A7E_4799);
    let body = |m: &mut Mat, root: [f32; 4]| {
        *m = Mat::IDENTITY;
        m.translate([root[0], root[1], root[2]]);
        if scaled {
            m.scale([sx, 1.0, sx]);
        }
    };
    for (i, bones) in LIMB_BONES.iter().enumerate() {
        let l = &mut s.sk.limbs[i];
        let d = [l.end[0] - l.root[0], l.end[1] - l.root[1], l.end[2] - l.root[2]];
        l.len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2] + eps;
        l.len = l.len2.abs().sqrt();
        let r2 = normalize([d[0], d[1], d[2], 0.0]);
        let (mut a, mut b);
        if l.reach < l.len {
            (a, b) = (0, 0);
            let k = div(l.reach, l.len);
            for j in 0..3 {
                l.end[j] = l.root[j] + (l.end[j] - l.root[j]) * k;
            }
            (l.len, l.len2) = (l.reach, l.reach2);
        } else if eps < l.len {
            a = i32::from(acos(div(l.len2 + l.upper2 - l.lower2, (l.len + l.len) * l.upper)));
            b = i32::from(acos(div(l.len2 + l.lower2 - l.upper2, (l.len + l.len) * l.lower)));
        } else {
            (a, b) = (0x4000, 0x4000);
        }
        if i == 0 || i == 2 {
            (a, b) = (-a & 0xFFFF, -b & 0xFFFF);
        }
        let mut m = Mat::IDENTITY;
        body(&mut m, l.root);
        let mut r1 = [l.dir[0], l.dir[1], l.dir[2]];
        let dot = r1[0] * r2[0] + r1[1] * r2[1] + r1[2] * r2[2];
        r1[2] -= dot * r2[2];
        r1[0] -= dot * r2[0];
        r1[1] -= dot * r2[1];
        let r1 = normalize([r1[0], r1[1], r1[2], 0.0]);
        let r0 = [r1[1] * r2[2] - r1[2] * r2[1], r1[2] * r2[0] - r1[0] * r2[2], r1[0] * r2[1] - r1[1] * r2[0], 0.0];
        m = Mat([r0, r1, r2, [0.0, 0.0, 0.0, 1.0]]).mul(&m);
        m.rot_y(a);
        s.sk.bones[bones[0]] = m;
        m.translate([0.0, 0.0, l.upper]);
        m.rot_y(-a - (b - 0x8000));
        s.sk.bones[bones[3]] = m;
        body(&mut m, l.root);
        m.translate([l.end[0] - l.root[0], l.end[1] - l.root[1], l.end[2] - l.root[2]]);
        if i >= 2 {
            let [nx, ny, nz] = g.normal(l.end[0], l.end[2]);
            if nx != 0.0 || nz != 0.0 {
                let h = (nx * nx + nz * nz).abs().sqrt();
                let (turn, lean) = (i32::from(atan2(nx, nz)), i32::from(atan2(h, ny)));
                m.rot_y(turn);
                m.rot_x(lean);
                m.rot_y(-turn);
            }
        }
        m.rot_y(yaw);
        let r = pose.limbs[i].rot;
        m.rot_z(r[2]);
        m.rot_y(r[1]);
        m.rot_x(r[0]);
        s.sk.bones[bones[1]] = m;
    }
}

/// 0x291F58: player `p`'s nudge (s8 [64F0E0]: 0x52FDF0 added to the position, the pelvis's axes and bones 0..16
/// once), the scale as drawn, then per bone 0..14 its place (kept with the one before) and its hit shapes (0x292228).
/// 0x52F1D0: the slots of the other side's bones (with [64E440] -1; else 0x4F1AF8, the same slot)
pub(super) const PAIRS: [u8; 16] = [0, 1, 2, 9, 10, 11, 12, 13, 14, 3, 4, 5, 6, 7, 8, 15];

/// Pelvis shape 15 is recorded before the horizontal wall correction.
/// Use its displaced location only for contact, leaving the native root
/// and replay data at the point the skeleton task sampled them.
pub(super) fn body_point(side: &doa2::commands::Side, slot: usize, mut point: [f32; 4]) -> [f32; 4] {
    if slot == 15 {
        for axis in [0, 2] {
            if side.sk.nudge[axis] != 0.0 {
                point[axis] += side.pos[axis] - side.sk.root.0[3][axis];
            }
        }
    }
    point
}

/// 0x278790 (the hit task 0x279118, after the motion task, but in phases 3 / 5 or with [64E452]): both +0x3E cleared;
/// per player with +0x39 1 and no hit yet ([64E438]), 0x278870: the first of its attack spheres on (0x48C250's kind
/// 1, slot by [64EDF8]) that touches one of the foe's hit shapes (0x48C290's kind 1 sphere 0x278C28, 3 capsule
/// 0x278D38) lands: [64E448] / [64E450] the slots, the foe's +0x47 by its slot (0x278BA8), +0x3E 1, [64E438] 1 out
/// of state 5. shortcut: the contact point copied to 0x4F1B18 + 0xC p (from 0x4F1B08, never written in a fight)
/// is not kept; port it with the hit sparks if they read it.
pub fn contacts(f: &mut Fight) {
    if f.e452 != 0 || f.e4e1 == 3 || f.e4e1 == 5 {
        return;
    }
    for s in &mut f.sides {
        s.b3e = 0;
    }
    let slot = |s: &doa2::commands::Side, i: usize| if s.sc.e440 == -1 { usize::from(PAIRS[i]) } else { i };
    for p in 0..2 {
        let (s, foe) = (&f.sides[p], &f.sides[p ^ 1]);
        if s.b39 != 1 || s.sc.e438 != 0 {
            continue;
        }
        let hit = (0..15).find_map(|i| {
            let on = s.sc.hp19[slot(s, i)][0];
            if on != 1 || s.sk.hit_radius[i] < 0.0 {
                return None;
            }
            let (at, r) = (s.sk.hits[i], s.sk.hit_radius[i]);
            (0..16)
                .find(|&j| match (on, foe.sc.hp20[slot(foe, j)][0]) {
                    (1, 1) if foe.sk.radius[j] >= 0.0 => touch_sphere(at, body_point(foe, j, foe.sk.spheres[j]), r + foe.sk.radius[j]),
                    (1, 3) if foe.sk.cap_radius[j] >= 0.0 => touch_capsule(foe.sk.capsules[j].map(|end| body_point(foe, j, end)), at, foe.sk.cap_radius[j] + r),
                    _ => false,
                })
                .map(|j| (i, j))
        });
        if let Some((i, j)) = hit {
            let st = f.sides[p].state;
            let foe = &mut f.sides[p ^ 1];
            foe.e450 = j as u8;
            foe.b47 = match j {
                1 => 0,
                3 | 7 | 9 | 0xD => 2,
                _ => 1,
            };
            let s = &mut f.sides[p];
            (s.e448, s.b3e) = (i as u8, 1);
            if st != 5 {
                s.sc.e438 = 1;
            }
        }
    }
}

/// 0x278C28: sphere `b` within `r` of `a` (each axis first).
pub(super) fn touch_sphere(a: [f32; 4], b: [f32; 4], r: f32) -> bool {
    let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    dy.abs() <= r && dx.abs() <= r && dz.abs() <= r && dx * dx + dy * dy + dz * dz <= r * r
}

/// 0x278D38: point `b` within `r` of the capsule `c`'s segment, beside it only (not past its ends).
pub(super) fn touch_capsule(c: [[f32; 4]; 2], b: [f32; 4], r: f32) -> bool {
    let [a, e] = c;
    let (ex, ey, ez) = (e[0] - a[0], e[1] - a[1], e[2] - a[2]);
    let (bx, by, bz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let dot = ex * bx + ey * by + ez * bz;
    let len = ex * ex + ey * ey + ez * ez;
    if !(0.0 < dot && dot < len) {
        return false;
    }
    let t = dot / len;
    let (x, y, z) = (bx - t * ex, by - t * ey, bz - t * ez);
    x * x + y * y + z * z <= r * r
}

pub fn shapes(f: &mut Fight, d: &Fighter, p: usize) {
    let (e452, e4e1) = (f.e452, f.e4e1);
    let s = &mut f.sides[p];
    if s.sk.nudged != 0 && e452 == 0 && e4e1 != 3 {
        let v = s.sk.nudge;
        for i in 0..3 {
            s.pos[i] += v[i];
            s.sk.fwd[i] += v[i];
            s.sk.up[i] += v[i];
        }
        for b in &mut s.sk.bones[..17] {
            for i in 0..3 {
                b.0[3][i] += v[i];
            }
        }
        s.sk.nudged = 0;
    }
    s.sk.scale = s.sc.f2c8;
    for i in 0..15 {
        let s = &mut f.sides[p];
        s.sk.joints[i] = s.sk.bones[i].0[3];
        if e452 != 0 {
            continue;
        }
        s.sk.joints_was[i] = [s.sk.joints[i], s.sk.joints_was[i][0]];
        // 0x292228
        if e4e1 == 3 || e4e1 == 5 {
            continue;
        }
        s.sk.mirror = u8::from(i >= 9 && i != 15);
        let mut pair = i;
        if s.sc.e440 == -1 {
            pair = usize::from(PAIRS[i]);
            if i < 3 {
                s.sk.mirror = 1;
            }
        }
        if [10, 14, 0x17, 0x12, 0x10].contains(&s.chr) {
            continue;
        }
        let m = s.sk.bones[i];
        if s.b39 == 1 {
            // 0x292360
            let [on, at] = s.sc.hp19[pair];
            if on == 1 {
                if let Some(&[x, y, z, r]) = d.hit_spheres.get(usize::from(at)) {
                    let sk = &mut s.sk;
                    sk.hits[i] = m.apply([if sk.mirror != 0 { -x } else { x }, y, -z], 1.0);
                    sk.hit_radius[i] = r;
                } else {
                    // A missing record must not reuse the last active
                    // attack at this slot. Zero is a valid point strike.
                    s.sk.hit_radius[i] = -1.0;
                }
            }
        }
        hit_shape(f, d, p, i, pair, &m);
    }
}

/// 0x292440 (the player's hit-shape pair `pair` (0x48C290 + 0x20p): kind 1 a sphere 0x292488, 3 a capsule 0x292538,
/// by its index into bin [16] / [14]) into shape `slot`: the shape through `m` (x mirrored by [64F348], z negated).
fn hit_shape(f: &mut Fight, d: &Fighter, p: usize, slot: usize, pair: usize, m: &Mat) {
    let s = &mut f.sides[p];
    let [kind, at] = s.sc.hp20[pair];
    let mirror = s.sk.mirror != 0;
    let sk = &mut s.sk;
    match kind {
        1 => {
            let Some(&[x, y, z, r]) = d.spheres.get(usize::from(at)) else {
                sk.radius[slot] = -1.0;
                return;
            };
            sk.spheres[slot] = m.apply([if mirror { -x } else { x }, y, -z], 1.0);
            sk.radius[slot] = r;
        }
        3 => {
            let Some(&[x, y, z, x2, y2, z2, r]) = d.capsules.get(usize::from(at)) else {
                sk.cap_radius[slot] = -1.0;
                return;
            };
            let (x, x2) = if mirror { (0.0 - x, 0.0 - x2) } else { (x, x2) };
            sk.capsules[slot] = [m.apply([x, y, -z], 1.0), m.apply([x2, y2, -z2], 1.0)];
            sk.cap_radius[slot] = r;
        }
        _ => {}
    }
}

/// The wings' state (0x231BA8's record +0x10..): +0 the mode taken, +1 the loop's speed, +2 the phase, +3 1: looping,
/// +4 the blend's frames left, +6 the key frame, +0xA the bones' x / y / z angles, +0x1C the keys followed (None: the
/// rest angles).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wing {
    pub mode: u8,
    pub speed: u8,
    pub phase: u8,
    pub looping: u8,
    pub count: i16,
    pub frame: u16,
    pub ang: [[u16; 3]; 3],
    pub key: Option<u16>,
}

/// 0x231348 / 0x231448: angle `a` a part `t` of the shorter way to `b` (the step at most `max`; none: `b`).
fn toward(a: &mut u16, b: u16, t: f32, max: i32) {
    if *a == b {
        return;
    }
    let d = i32::from(b.wrapping_sub(*a));
    let d = if d > 0x8000 { d - 0x10000 } else { d };
    let s = ((d as f32 * t) as i32).clamp(-max, max);
    *a = if s == 0 { b } else { (i32::from(*a) + s) as u16 };
}

/// 0x231BA8 (the physics task's kind 5 record, Tengu's wings): [64E258 + slot] a new mode (below 5: 0 back to the
/// rest angles (phase 2: 0.15 of the way, at most 0x38E a frame), 1..3 to the key frames 0 / 35 / 60 in [64E260]
/// frames (phase 1, then held: phase 0), 4 the keys looped at 10 - [64E260] frames a frame (at least 1), reached in 15);
/// not while [64E452]. Bones 17..19 from the chest (bone 0) each at its place, turned z, y, x; 20..22 their mirror (x
/// place, z and y angles negated).
/// shortcut: phase 3 (0x232024; nothing here sets it) and the draw nodes (+0x38, 0x2A8900) are not ported.
pub fn wings(f: &mut Fight, d: &Fighter, p: usize) {
    let s = &f.sides[p];
    let Some(Some(w)) = d.wings.get(usize::from(s.b2)) else { return };
    let slot = usize::from(s.b61);
    let (mode, speed) = (f.e258.get(slot).copied().unwrap_or(0), f.e260.get(slot).copied().unwrap_or(0));
    let pause = f.e452 != 0;
    let k = &mut f.sides[p].wing;
    if !pause {
        if mode != k.mode && mode < 5 {
            k.mode = mode;
            match mode {
                0 => (k.frame, k.looping, k.key, k.phase) = (0x3C, 0, None, 2),
                4 => (k.looping, k.phase, k.speed, k.count) = (1, 1, speed, 0xF),
                _ => {
                    k.frame = [0, 0x23, 0x3C][usize::from(mode - 1)];
                    (k.looping, k.key, k.phase, k.count) = (0, Some(k.frame), 1, i16::from(speed));
                }
            }
        }
        if k.looping == 1 {
            k.speed = speed;
            let v = 10 - i32::from(k.speed);
            k.frame = k.frame.wrapping_add(if v > 0 { v } else { 1 } as u16);
            if k.frame >= w.frames {
                k.frame = k.frame.wrapping_sub(w.frames);
            }
            k.key = Some(k.frame);
        }
        let to = |i: usize| match k.key {
            None => w.rest[i],
            Some(n) => w.keys[i].get(usize::from(n)).copied().unwrap_or(w.rest[i]),
        };
        let to: [[u16; 3]; 3] = std::array::from_fn(to);
        match k.phase {
            0 => k.ang = to,
            1 => {
                let t = 1.0 / f32::from(k.count);
                for (a, b) in k.ang.iter_mut().zip(to) {
                    for (a, b) in a.iter_mut().zip(b) {
                        toward(a, b, t, i32::MAX);
                    }
                }
                k.count -= 1;
                if k.count <= 0 {
                    k.phase = 0;
                }
            }
            2 => {
                for (a, b) in k.ang.iter_mut().zip(to) {
                    for (a, b) in a.iter_mut().zip(b) {
                        toward(a, b, f32::from_bits(0x3E19_999A), 0x38E);
                    }
                }
            }
            _ => {}
        }
    }
    let (ang, sk) = (f.sides[p].wing.ang, &mut f.sides[p].sk);
    for (mirror, first) in [(false, 17), (true, 20)] {
        let mut m = sk.bones[0];
        for i in 0..3 {
            let (pl, a) = (w.places[i], ang[i].map(i32::from));
            m.translate([if mirror { -pl[0] } else { pl[0] }, pl[1], pl[2]]);
            let flip = |v: i32| if mirror { -v } else { v };
            m.rot_z(flip(a[2]));
            m.rot_y(flip(a[1]));
            m.rot_x(a[0]);
            sk.bones[first + i] = m;
        }
    }
}

#[cfg(test)]
mod collision_tests {
    use super::*;

    #[test]
    fn wall_nudge_keeps_the_pelvis_shape_with_the_body_once() {
        for kind in [1, 3] {
            let mut f = Fight::default();
            let s = &mut f.sides[1];
            s.sc.hp20[15] = [kind, 0];
            s.sk.nudged = 1;
            s.sk.nudge = [1.0, 0.0, -0.25];
            s.sk.capsules[15][1][1] = 0.4;
            for _ in 0..2 {
                shapes(&mut f, &Fighter::default(), 1);
                let sk = &f.sides[1].sk;
                let query = |p| body_point(&f.sides[1], 15, p);
                assert_eq!(sk.root.0[3][0], 0.);
                assert_eq!(sk.bones[0].0[3][0], 1.);
                if kind == 1 {
                    assert_eq!(query(sk.spheres[15])[..3], [1., 0., -0.25]);
                } else {
                    assert_eq!(query(sk.capsules[15][0])[..3], [1., 0., -0.25]);
                    assert_eq!(query(sk.capsules[15][1])[..3], [1., 0.4, -0.25]);
                }
            }
        }
    }

    #[test]
    fn a_missing_shape_cannot_replay_the_last_hit() {
        let mut f = Fight::default();
        let data = Fighter { hit_spheres: vec![[0., 0., 0., 0.1]], spheres: vec![[0., 0., 0., 0.1]], ..Default::default() };
        f.sides[0].b39 = 1;
        for (attack, hurt, expected) in [(0, 0, 1), (1, 0, 0), (0, 1, 0), (0, 0, 1)] {
            f.sides[0].sc.e438 = 0;
            f.sides[0].sc.hp19[0] = [1, attack];
            f.sides[1].sc.hp20[0] = [1, hurt];
            shapes(&mut f, &data, 0);
            shapes(&mut f, &data, 1);
            contacts(&mut f);
            assert_eq!(f.sides[0].b3e, expected);
        }
    }
}
