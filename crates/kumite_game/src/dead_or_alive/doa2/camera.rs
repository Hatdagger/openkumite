//! The camera task 0x217E30 (SLUS_200.71; doa2core RE.md "Session 15"), its main camera (slot 0 of 0x4438E0, 0x860
//! bytes) and globals (+0x2180..). A frame: the fighters' distance and way (0x218708), their records (0x218790), the
//! fight's checks and triggers (0x218A68 / 0x2199E0), a pending request (0x21A188), the mode's wanted view (mode 1
//! 0x220560: the fight; mode 3 0x227A18: a program, a throw's), the view eased to it (0x21A4D0), the final view
//! (0x21AA70) shaken (0x21AB00 / 0x21B040) and kept off the floor (0x21ADF0), the side flags (0x21B9F0) and the
//! globals the game reads (0x21BBC8 / 0x21E068: [64E45A] the side, [64E480..] the eye and target, ...).
//! shortcut: the other slots, the free camera (0x217FA0's pads), the replays' records ([64F414] / [64F418], [64E4E1]
//! 3) and the round's start / end changes (0x218A68's other branches) are not ported; each spot says which.

use super::chooser::Common;
use super::commands::Fight;
use super::ground::{Ground, Wall};
use super::vmath::{atan2, cos16, madd, sin16, tan, Mat};
use crate::dead_or_alive::doa2;

const PI: f32 = std::f32::consts::PI;

/// The executable's camera data (the pack's `gameplay/camera.bin` at address `base`: the programs 0x4335A4.., the
/// triggers 0x43B7E8.., the shakes 0x3B8CB8); read by address, 0 outside it.
#[derive(Clone, Default)]
pub struct Data {
    pub base: u32,
    pub bytes: Vec<u8>,
    /// 0x21EBE0's view records' addresses per character and win pose (common.json "camera"."win_views")
    pub win_views: Vec<Vec<Vec<u32>>>,
}

impl std::fmt::Debug for Data {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "camera::Data({} bytes at {:#x})", self.bytes.len(), self.base)
    }
}

impl Data {
    fn u8(&self, a: u32) -> u8 {
        self.bytes.get(a.wrapping_sub(self.base) as usize).copied().unwrap_or(0)
    }
    fn u16(&self, a: u32) -> u16 {
        u16::from_le_bytes([self.u8(a), self.u8(a.wrapping_add(1))])
    }
    fn u32(&self, a: u32) -> u32 {
        u32::from(self.u16(a)) | u32::from(self.u16(a.wrapping_add(2))) << 16
    }
    fn f32(&self, a: u32) -> f32 {
        f32::from_bits(self.u32(a))
    }
    /// A program word's op (s16 +0) and the address past it (+2 its length in words).
    fn op(&self, pc: u32) -> (i16, u32) {
        (self.u16(pc) as i16, pc.wrapping_add((i32::from(self.u16(pc.wrapping_add(2)) as i16) * 4) as u32))
    }
}

/// A view (0x38 bytes): the eye (+0), the target (+0x10), the pitch and yaw (+0x20 / +0x24, s16 / u16 in an i32),
/// +0x28, the distance (+0x2C), the field of view and the roll (+0x30 / +0x34, radians).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub pitch: i32,
    pub yaw: i32,
    pub x28: i32,
    pub dist: f32,
    pub fov: f32,
    pub roll: f32,
}

/// A point track of a program (0xA0 bytes: the target's +0x420, the eye's +0x4C0): the start and end in the matrix's
/// space (+0 / +0x30) and a curve's middle points (+0x10 / +0x20), the point (+0x40), the matrix (+0x50: its offset in the camera, 0x620 the stage's), the kind
/// (+0x6C: 1 a point, 2 eased, 3 a curve) and the one before (+0x70), the easing (+0x74), the frames (+0x78), the frame (+0x7C) and its
/// sub-frame (+0x80), the wait (+0x84) and its counter (+0x88), +0x8C, the program (+0x94, an address).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Track {
    pub start: [f32; 4],
    pub mid: [[f32; 4]; 2],
    pub end: [f32; 4],
    pub out: [f32; 4],
    pub mat: u32,
    pub kind: i32,
    pub last: i32,
    pub ease: i32,
    pub total: i32,
    pub step: i32,
    pub sub: i32,
    pub wait: i32,
    pub count: i32,
    pub x8c: i32,
    pub pc: u32,
}

/// A value track of a program (0x5C bytes: the roll's +0x560, the field of view's +0x5BC, degrees): the value now
/// (+0x10), two frames before (+0x14), the new one (+0x18) and where it is read from (+0x1C), the kind (+0x34: 1 set),
/// the frames (+0x3C / +0x40 / +0x44), the wait and its counter (+0x48 / +0x4C), +0x50, the program (+0x54).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scalar {
    pub cur: f32,
    pub prev: f32,
    pub val: f32,
    pub src: u32,
    pub kind: i32,
    pub x3c: i32,
    pub x40: i32,
    pub x44: i32,
    pub wait: i32,
    pub count: i32,
    pub x50: i32,
    pub pc: u32,
}

/// A fighter's record (+0x29E0 + 0x20p): the position kept (+0), +0x10 1 in states 7..9 / 0xF, +0x11 that or the
/// action changed, +0x12 a position kept (actions 0xC4 / 0xC5), +0x13 a special action (0x443578), +0x14 actions
/// 0x237..0x23A in those states, +0x15 [64FBA0 + p] 2 or 4.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rec {
    pub pos: [f32; 3],
    pub b10: u8,
    pub b11: u8,
    pub b12: u8,
    pub b13: u8,
    pub b14: u8,
    pub b15: u8,
}

/// The fighter a frame before (+0x2A20 + 0x20p): its position, +0x20, action, +0, +0x3E, +0x5A, state, the record's
/// +0x10, +0x5D, +0x5E, the record's +0x12.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Last {
    pub pos: [f32; 3],
    pub h10: u16,
    pub h12: u16,
    pub b14: u8,
    pub b15: u8,
    pub b16: u8,
    pub b17: u8,
    pub b18: u8,
    pub b19: u8,
    pub b1a: u8,
    pub b1b: u8,
}

/// The main camera (fields `xNNN` at +0xNNN of 0x4438E0, globals `x2NNN` at +0x2NNN) and the globals 0x21E068 writes
/// (`eNNN` at 0x64ENNN).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Camera {
    /// the view (+0), the wanted one (+0x38), the one a mode keeps (+0x70), the final one drawn (+0xA8), the two
    /// before (+0x818, +0x7E0)
    pub cur: View,
    pub want: View,
    pub keep: View,
    pub fin: View,
    pub was: [View; 2],
    /// the easing's (0x2219B8 / 0x21D558): divisors +0xE0.. and dead zones +0x118..
    pub xe0: f32,
    pub xe4: f32,
    pub xe8: f32,
    pub xf0: f32,
    pub xf4: f32,
    pub xf8: f32,
    pub x100: i32,
    pub x104: i32,
    pub x108: i32,
    pub x10c: f32,
    pub x110: f32,
    pub x114: f32,
    pub x118: f32,
    pub x11c: f32,
    pub x120: f32,
    pub x128: f32,
    pub x12c: f32,
    pub x130: f32,
    pub x138: i32,
    pub x13c: i32,
    pub x140: i32,
    pub x144: f32,
    pub x148: f32,
    pub x14c: f32,
    /// frames +0x3C0 / +0x3C2 and the bytes +0x3C4 (0x21B9F0)
    pub x3c0: i16,
    pub x3c2: i16,
    pub x3c4: [u8; 32],
    /// the shake: its sequence (+0x3E4, an address), +0x3E8 on, +0x3E9 sideways, +0x3EA / +0x3EB the one running /
    /// asked (0x21E610), +0x3EC looped, +0x3ED its index
    pub shake: u32,
    pub x3e8: u8,
    pub x3e9: u8,
    pub x3ea: u8,
    pub x3eb: i8,
    pub x3ec: u8,
    pub x3ed: u8,
    /// a request (+0x3F0, 0x18 bytes: +2 1 a new mode's setup, +4 its flags, +8 a fighter, +0xC a program) of mode
    /// +0x408 (+0x409 1: pending)
    pub req: [u32; 6],
    pub x408: u8,
    pub x409: u8,
    /// mode 1's lean (+0x410), height (+0x414), turn (+0x418) and +0x41C
    pub x410: f32,
    pub x414: f32,
    pub x418: i32,
    pub x41c: u8,
    /// mode 3's tracks (target, eye; roll, field of view), matrices (+0x620 the stage's, +0x660 / +0x6A0 the
    /// fighters', +0x6E0 the stage's a frame before), +0x720 (1: the stage's follows the fighter), the wait / its
    /// counter / the program (+0x724 / +0x728 / +0x72C), the mode after it (+0x730), +0x734 mirrored, +0x735, +0x737
    pub tracks: [Track; 2],
    pub scalars: [Scalar; 2],
    pub stage: Mat,
    pub players: [Mat; 2],
    pub stage_was: Mat,
    pub x720: u32,
    pub x724: i32,
    pub x728: i32,
    pub x72c: u32,
    pub x730: u32,
    pub x734: u8,
    pub x735: u8,
    pub x737: u8,
    /// mode 5's frames left and all (+0x740 / +0x744)
    pub x740: i32,
    pub x744: i32,
    /// mode 6's (a fall to the lower floor): the stage's view (+0x784, -1 none), the side falling (+0x786: 2 both or
    /// none), +0x788, +0x78A
    pub x784: i16,
    pub x786: i16,
    pub x788: i16,
    pub x78a: i16,
    /// mode 4's frames and frame (+0x790 / +0x794), the eye behind (+0x798), +0x79A
    pub x790: i32,
    pub x794: i32,
    pub x798: u16,
    pub x79a: u16,
    /// mode 11's (win_mode): the winner's +0x14, the frame, the view record, the character, costume, pose, +0x3A
    pub x764: u32,
    pub x768: i32,
    pub x76c: i32,
    pub x770: u16,
    pub x772: u16,
    pub x774: i16,
    pub x776: i16,
    /// flags +0x7B0..+0x7B4, the nearest distance +0x7C0, counters +0x7C4 / +0x7C6
    pub x7b0: u8,
    pub x7b1: u8,
    pub x7b2: u8,
    pub x7b3: u8,
    pub x7b4: u8,
    pub x7c0: f32,
    pub x7c4: u16,
    pub x7c6: u16,
    /// +0x7C9 / +0x7CA the views' kinds, +0x7CB the mode, +0x7CC 1: it starts, +0x7CD, +0x7CE eased, +0x7CF a cut,
    /// +0x7D0..+0x7D3, the phase kept (+0x7D5 [64E4E1], +0x7D6 [64E308], +0x7D7 [64E4E0], +0x7D8 [64E312], +0x7D9 the
    /// stage, +0x7DA [64E4F1]), the side flags +0x7DB / +0x7DC, +0x7DD the fighter followed, +0x7DE, +0x7DF, the mode
    /// and side a frame before (+0x850 / +0x851)
    pub x7c9: u8,
    pub x7ca: u8,
    pub x7cb: u8,
    pub x7cc: u8,
    pub x7cd: u8,
    pub x7ce: u8,
    pub x7cf: u8,
    pub x7d0: u8,
    pub x7d1: u8,
    pub x7d2: u8,
    pub x7d3: u8,
    pub x7d5: u8,
    pub x7d6: u8,
    pub x7d7: u8,
    pub x7d8: u8,
    pub x7d9: u8,
    pub x7da: u8,
    pub x7db: u8,
    pub x7dc: u8,
    pub x7dd: u8,
    pub x7de: u8,
    pub x7df: u8,
    pub x850: u8,
    pub x851: u8,
    /// the globals: the fighters' records and copies, +0x2A74, +0x2A80 the way kept, +0x2A86, +0x2A88
    pub rec: [Rec; 2],
    pub last: [Last; 2],
    /// +0x2A60 / +0x2A70: the point and step a wall throw turns the stage round (0x21F110, 0x227C40 with +0x2A74 1)
    pub x2a60: [f32; 3],
    pub x2a70: i32,
    pub x2a74: u8,
    pub x2a80: u32,
    /// the win pose's view record (0x21EBE0; 0xFF none)
    pub x2a84: u8,
    pub x2a86: u8,
    pub x2a88: u8,
    /// 0x21E068's: [64E470] the roll (65536 a turn), [64E480] / [64E490] the eye / target, [64E468] / [64E46C] the
    /// pitch / yaw, f32 [64E4A0] the field of view (degrees), [64E464] the mode, [64E465] the shake
    pub e470: i32,
    pub e480: [f32; 3],
    pub e490: [f32; 3],
    pub e468: i32,
    pub e46c: i32,
    pub e4a0: f32,
    pub e464: u8,
    pub e465: u8,
}

/// The way the game's code turns its wall kinds into "a wall" for the camera: 9.. but 0xA, 0xC, 0xE, 0x10, 0x14, 0x16.
fn wall(kind: u32) -> bool {
    kind >= 9 && ![0xA, 0xC, 0xE, 0x10, 0x14, 0x16].contains(&kind)
}

/// 0x307CD8: the nearest wall edge (0x306090 mode 2); none: kind and distance 0.
fn near(g: &Ground, x: f32, z: f32) -> Wall {
    g.nearest(x, z, 2)
}

/// 0x21D868: the distance of (`ax`, `az`) and (`bx`, `bz`).
fn dist2(ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let (dx, dz) = (bx - ax, bz - az);
    (dx * dx + dz * dz).sqrt()
}

/// 0x21D768: angle `v` turned toward `to` the short way by what is past the dead zone `dz` over `div`, at most `max`
/// a frame (none below 0), kept in 0..0xFFFF.
fn turn_to(v: &mut i32, to: i32, dz: i32, div: f32, max: i32) {
    if div == 0.0 {
        return;
    }
    let d = to.wrapping_sub(*v) & 0xFFFF;
    if d != 0 && dz < d && d < 0x10000 - dz {
        let by = |e: i32| {
            let t = ((e - dz) as f32 / div) as i32;
            let t = if max < t { max } else { t };
            if (t as f32) < 0.0 {
                0
            } else {
                t
            }
        };
        *v = if d <= 0x8000 { v.wrapping_add(by(d)) } else { v.wrapping_sub(by(0x10000 - d)) };
    }
    *v &= 0xFFFF;
}

/// 0x21D6A8: `v` moved toward `to` by what is past the dead zone `dz` over `div`, at most `max` a frame.
fn approach(v: &mut f32, to: f32, dz: f32, div: f32, max: f32) {
    if div == 0.0 {
        return;
    }
    let d = to - *v;
    if dz < d {
        let mut t = (d - dz) / div;
        if max < t {
            t = max;
        }
        if t < 0.0 {
            t = 0.0;
        }
        *v += t;
    } else if d < 0.0 - dz {
        let mut t = (d + dz) / div;
        if 0.0 < t {
            t = 0.0;
        }
        if t < 0.0 - max {
            t = 0.0 - max;
        }
        *v += t;
    }
}

impl View {
    /// 0x21C1B0 kind 1: the yaw, pitch and distance from the eye and target; kind 0: the eye from the target, the
    /// angles and the distance. shortcut: kind 2 (never in a fight).
    pub(super) fn angles(&mut self, kind: u8) {
        if kind == 0 {
            let h = self.dist * cos16(self.pitch);
            self.eye[0] = self.target[0] + h * sin16(self.yaw);
            self.eye[1] = self.target[1] + self.dist * sin16(self.pitch);
            self.eye[2] = self.target[2] + h * cos16(self.yaw);
        }
        if kind != 1 {
            return;
        }
        let (dx, dz) = (self.eye[0] - self.target[0], self.eye[2] - self.target[2]);
        self.x28 = 0;
        self.yaw = atan2(dx, dz).into();
        let h = (dx * dx + dz * dz).sqrt();
        let p = i32::from(atan2(self.eye[1] - self.target[1], h));
        self.pitch = if 0x8000 < p { p - 0x10000 } else { p };
        let (x, y, z) = (self.target[0] - self.eye[0], self.target[1] - self.eye[1], self.target[2] - self.eye[2]);
        self.dist = ((x * x + y * y) + z * z).sqrt();
    }
}

impl Camera {
    /// 0x21D558: the easing's defaults and flags.
    fn init(&mut self) {
        (self.x7b0, self.x12c, self.x138, self.x13c, self.x144, self.x418, self.x3e8) = (1, 0.01, 0xB6, 0x71C, 0.1, 0, 1);
        (self.x7ca, self.x7c9, self.x7ce, self.x7cf, self.x7d0, self.x7d1, self.x7d2) = (0, 0, 0, 0, 1, 1, 1);
        (self.x7b1, self.x7b2, self.x7b3, self.x7b4) = (0, 0, 0, 0);
        (self.x118, self.x11c, self.x120, self.x128, self.x130, self.x140, self.x148, self.x14c) = (0.1, 0.01, 0.1, 0.1, 0.1, 0, 0.0, 0.0);
    }

    /// 0x21C558 (after the slot's 0x860 bytes zeroed): the easing (0x21D558), the matrices identity, the views at
    /// 0.925 high, 3.5 away, the field of view [64ABA4], the phase 5, mode 1.
    pub(super) fn set_up(&mut self, e4e0: u8, e2e0: u8) {
        self.init();
        let one = Mat([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        (self.stage, self.players) = (one, [one, one]);
        (self.x7c0, self.x7d5, self.x3e8, self.x7ca, self.x7c9, self.x7cb, self.x7cc, self.x7ce) = (3.5, 5, 1, 1, 1, 1, 1, 1);
        (self.x3ea, self.x3eb, self.x3ec, self.x3ed, self.x7d6, self.x7d2, self.x7d7, self.x7d0) = (0, 0, 0, 0, 0, 1, e4e0, 1);
        (self.x7d1, self.x7db, self.x7d3, self.x851, self.x7d9) = (1, 0, 0, 0, e2e0);
        (self.x100, self.x104, self.x108, self.x10c, self.x114, self.xe0, self.xe8, self.xe4) = (16, 16, 16, 4.0, 16.0, 24.0, 24.0, 24.0);
        (self.xf0, self.xf4, self.xf8, self.x110, self.x3c0, self.x3c2) = (4.0, 16.0, 4.0, 16.0, 0x7FFE, 0);
        let fov = f32::from_bits(0x3F1E_9D93);
        let v = |dist| View { eye: [0.0, 0.925, 3.5], target: [0.0, 0.925, 0.0], dist, fov, ..View::default() };
        (self.cur, self.want, self.fin) = (v(3.5), v(0.0), v(3.5));
        self.want.dist = 3.5;
        self.keep.fov = fov;
        self.was = [self.cur, self.cur];
    }

    /// 0x21DD90: mode `mode` asked for (with `req`, else none).
    pub(super) fn request(&mut self, mode: u8, req: Option<[u32; 6]>) {
        (self.x408, self.x409, self.req) = (mode, 1, req.unwrap_or_default());
    }

    /// 0x21E610: shake `v` (mod 25) asked for (the scripts' ops 0x13 / 0x35, the hit task's reset).
    pub fn shake(&mut self, v: i32) {
        self.x3eb = (if v < 0x19 { v } else { v % 25 }) as i8;
    }

    /// Matrix `at` (an offset in the camera: 0x620 / 0x660 / 0x6A0), None for another.
    fn mat(&self, at: u32) -> Option<Mat> {
        match at {
            0x620 => Some(self.stage),
            0x660 => Some(self.players[0]),
            0x6A0 => Some(self.players[1]),
            _ => None,
        }
    }
}

/// The camera task's frame (0x217E30's 0x217EA4 on: after the fight frame, before the next frame's random number).
pub fn frame(f: &mut Fight, c: &Common, g: &Ground) {
    // shortcut: 0x217FA0 (the pads' counters for the free camera) and 0x218568 (a queue, empty in a fight)
    // 0x2186D8 (shortcut: +0x2AD4 taken as 0)
    f.cam.x2a86 = u8::from(f.e452 != 0);
    f.between();
    records(f, c);
    // shortcut: +0x7D3 set (0x217EC4..) is not ported
    phase(f, c, g);
    pending(f, c);
    if f.cam.x2a86 == 0 {
        match f.cam.x7cb {
            1 => fight_mode(f, c, g),
            3 => program_mode(f, c, g),
            4 => opening_mode(f, g),
            5 => throw_mode(f, c, g),
            6 => fall_mode(f, c, g),
            8 => replay_mode(f, g),
            0xB => win_mode(f, c),
            // shortcut: modes 0, 2, 7, 9.. (the round's start and end) are not ported
            _ => {}
        }
        f.cam.x7cc = 0;
        f.cam.x7cd = 0;
        ease(&mut f.cam);
        keep_out(&mut f.cam);
        let k = &mut f.cam;
        k.cur.angles(k.x7c9);
        k.fin = View { x28: k.fin.x28, ..k.cur };
        shake(k, c);
    } else {
        keep_out(&mut f.cam);
        let k = &mut f.cam;
        k.cur.angles(k.x7c9);
        k.fin = View { x28: k.fin.x28, ..k.cur };
    }
    floors(f, c, g);
    // 0x21B3F0's first call (its matrices are the renderer's)
    f.cam.fin.angles(1);
    sides(f);
    end(f, g);
}

/// 0x325578 (stage 9's task, by [64E2E0] from 0x5CBDA0 at 0x308E84): its clocks [653102] and [6530E8] (in the fight
/// +1 a frame, 0x77F.. back to 0x707) shake the camera: [6530E8] at 0x243 (4) and 0x3BF, 0x3FB, 0x5DB, 0x617 (3)
/// (0x32A2B8), then [653102] at 0x1BE, 0x1D7, 0x1F0, 0x20E and 0x617 (1; 0x32A3A0). shortcut: the clocks' start
/// ([64EF60], [65081C]), [64E4DF] 0 / 2, [64E54D] 7 on [6530E8], 0x32A3A0's sound check 0x272A08 (taken as loaded),
/// the sounds and the other stages' tasks are not ported.
pub fn stage_task(f: &mut Fight, g: &Ground) {
    match f.e2e0 {
        // 0x30FE80's 0x3103C8 (with [64E4DF]). shortcut: its skips with [64E4DF] 2 / [64E4F4] 1 and in replays
        // ([64EF60], [64E35B] 0x2B / 0x1B / 0x29) are not ported
        0 => {
            // 0x30FE50: [64E4E1] newly 0 or 3 (the round, the replay) loads the puffs again (0x310268); in phase 4 so
            // does a side's 0x2C76E8 changing (with +0x53; [652FD0 + p], 0 out of phase 4)
            let mut load = f.e4e1 != f.x081d && matches!(f.e4e1, 0 | 3);
            for p in 0..2 {
                let held = f.e4e1 == 4 && f.sides[p].b53 != 0 && doa2::skeleton::story_hold(f, p);
                if f.e4e1 == 4 && f.sides[p].b53 != 0 && held != f.s0.held[p] {
                    load = true;
                }
                f.s0.held[p] = held;
            }
            if load {
                // (the puffs' places, the list and the puffers' places and counts kept)
                let s = f.s0;
                f.s0 = Puffs { puff: s.puff.map(|p| Puff { used: 0, ..p }), last: -1, feet: [[0; 5]; 2], puffer: s.puffer.map(|u| (u.0, 0x78, u.2, 0)), wait: 0, ..s };
            }
            if f.e4df != 0 {
                zero(f, g);
            }
        }
        9 => nine(f),
        // 0x3151D0 (the draws while [65301A] < 0x1E): 0x317CA0's eight floats (unless paused), then while it is < 0x14
        // 0x317758's two floats (with [64E4DF]) 8 times, 4 more when the target is above 3.0. shortcut: [65301A] (0x46
        // on 0x3160D8's event for a 0x675BE0 record, 0x31612C) taken as 0; port it when a trace reaches that event
        2 => {
            if f.e452 == 0 {
                (0..8).for_each(|_| _ = f.rng_f());
            }
            if f.e4df != 0 {
                let n = if 3.0 < f.cam.e490[1] { 12 } else { 8 };
                (0..2 * n).for_each(|_| _ = f.rng_f());
            }
        }
        // 0x33B648: the blast's trigger (0x33C4F8, not in phase 3), 0x33DB70's float, the blast (0x33C7B0), then
        // (unless paused) a rand when [65329C] turns over (0x33BA08)
        20 => {
            if f.e4e1 != 3 {
                blast_set_off(f);
            }
            f.rng_f();
            blast(f);
            if f.e452 == 0 {
                f.x329c = f.x329c.wrapping_add(0x400);
                if f.x329c == 0 {
                    f.rand();
                }
            }
        }
        // 0x31DB68's end (0x31EADC). shortcut: its draws and the values at the stage's load are not ported
        5 => {
            if f.e4e1 == 3 && f.x081d != 3 {
                f.turbines = [0; 14];
            }
            spray_five(f);
            if f.e32d != 0 && f.spray_pause == 0 {
                lower_five(f);
            }
            // 0x3219D0: the surface used for splash crossings is two units
            // below the origin, with the swell from the preceding draw.
            let cycle = f.s5[1].wrapping_add(0x78) as f32;
            let swell = doa2::vmath::cos(f.s5[0].saturating_sub(1) as f32 / cycle * PI) * 0.03;
            splashes(f, g, swell - 2.0);
            if f.s5[0] == f.s5[1].wrapping_add(0x78).wrapping_mul(2) {
                f.s5[0] = 0;
                f.s5[1] = (f.rng_f() * 3.0 * 60.0) as u32;
            }
            if f.e452 == 0 {
                f.s5[0] = f.s5[0].wrapping_add(1);
            }
        }
        24 => twenty_four(f, g),
        31 => thirty_one(f),
        // 0x321FC8's 0x323CF8 (with [64E4DF], even paused): two floats for its draws. shortcut: its skip in replays
        // ([64EF60], [64E35B] 0x4A, [64EE2C] 0xFB..0x171) is not ported
        8 if f.e4df != 0 => {
            f.rng_f();
            f.rng_f();
        }
        19 => nineteen(f),
        36 => doa2::stage::Cage::step(f),
        37 => thirty_seven(f),
        // (stage 44's 0x36D6F0 runs the same parts)
        38 | 44 => thirty_eight(f, g),
        _ => {}
    }
    // 0x309420 (after the stage's task): [65081D] the phase it saw
    f.x081d = f.e4e1;
}

/// 0x33C4FC: stage 20's blast reset in phase 4 (once, [65327C] 0) and on the phase turning 0; set off (1) while a
/// side is held by a danger wall (+0x40 4 or +0x63 2). shortcut: its place, way and the 22 barrels' flags
/// (0x5ED898, 0x689738; drawing only) and the replay record's +0x48 are not ported.
fn blast_set_off(f: &mut Fight) {
    if f.e4e1 == 4 && f.x081d != 4 && f.s20[2] == 0 {
        f.s20[0] = 0;
    }
    if f.e4e1 == 0 && f.x081d != 0 {
        f.s20 = [0; 3];
    }
    if f.sides.iter().any(|s| s.b40 == 4 || s.b63 == 2) {
        f.s20[0] = 1;
    }
}

/// 0x33C7B0: stage 20's blast: set off (1) its fuse of 2 frames and [65327C] 0x32; then 0x5A frames burning (3) from
/// 10 flames (0x33CD28: 5 floats each) and 100 sparks (0x33D1D0: 7 floats, 2 rands each); [65327C] counted down
/// (not in phase 3, unless paused). shortcut: [64E32C] 2 while it runs (the effects read it), the burning's draws and
/// the pad's rumble are not ported.
fn blast(f: &mut Fight) {
    let paused = f.e452 != 0;
    match f.s20[0] {
        1 => (f.s20[0], f.s20[1], f.s20[2]) = (2, 2, 0x32),
        2 => {
            if !paused {
                f.s20[1] = f.s20[1].wrapping_sub(1);
            }
            if f.s20[1] == 0 {
                (f.s20[0], f.s20[1]) = (3, 0x5A);
                (0..50).for_each(|_| _ = f.rng_f());
                for _ in 0..100 {
                    (0..7).for_each(|_| _ = f.rng_f());
                    f.rand();
                    f.rand();
                }
            }
        }
        3 if !paused => {
            f.s20[1] = f.s20[1].wrapping_sub(1);
            if f.s20[1] == 0 {
                f.s20[0] = 4;
            }
        }
        _ => {}
    }
    if f.e4e1 != 3 && !paused && f.s20[2] != 0 {
        f.s20[2] -= 1;
    }
}

/// 0x3384B0 / 0x338560: stage 19's zone of a place (x, z): 5 with [64E313], else 0..4 by x -11.4 / 3.8 and z -2.6;
/// None in the middle behind z -2.6 (the camera's 6; 0x338560 then returns the camera's zone)
pub fn zone19(e313: u8, x: f32, z: f32) -> Option<u8> {
    let k = |w: u32| f32::from_bits(w);
    Some(if e313 != 0 {
        5
    } else if x <= k(0xC1366666) {
        u8::from(k(0xC0266666) < z)
    } else if k(0x40733333) < x {
        if z <= k(0xC0266666) {
            4
        } else {
            3
        }
    } else if k(0xC0266666) < z {
        2
    } else {
        return None;
    })
}

/// Stage 19's fences (task 0x335208): the 24 fences' states 0x686600 (0 / 1 by the camera's zone, 2 broken, 3 down),
/// the record's bytes 0x686E20 (1 standing, 0 broken this frame), the order they broke in 0x686E48, [653258] the
/// camera's zone and [653259] the one before, [65325A] the breaking's state (1 broken, 2 falling, 3 done),
/// [65325C] its frames left, [65325E] the last broken, [65325F] how many broke, [653260] 1 when two broke at once,
/// [65324E] / [65324F] the round [64E4CE] and [64E32D] it saw, [650810] / [650811] the sides' falls, 0x686E38 the
/// place of the last fence hit (0x339A00: where one falling with it lands), 0x6865A0 the broken fences' frames falling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fences {
    pub obj: [u8; 24],
    pub rec: [u8; 24],
    pub order: [u8; 24],
    pub zone: [u8; 2],
    pub state: u8,
    pub timer: u16,
    pub last: i8,
    pub count: u8,
    pub both: u8,
    pub was: [u8; 2],
    pub fall: [u8; 2],
    pub at: [f32; 3],
    pub falls: [u32; 24],
    pub pieces: Pieces,
}

/// A piece of stage 19's fences raining on the lower floor (0x6870A0 + 0x3C i): its place (+0) and the next one
/// (+0x10), how it turns (+0x1C: 0 not, 1 / 2 one way or the other), its frames to the next (+0x1D, +0x1E left),
/// +0x20, the frames + 0.5 cubed (+0x24), its angles (+0x2C, +0x28, +0x30 as turned), its size (+0x34), +0x38 0 while
/// kicked up from the floor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Piece {
    pub at: [f32; 3],
    pub to: [f32; 3],
    pub turn: u8,
    pub frames: u8,
    pub left: u8,
    pub x20: u32,
    pub x24: f32,
    pub rot: [u32; 3],
    pub x34: f32,
    pub falls: u8,
}

/// Stage 19's 60 pieces (task 0x33A598) and what kicks them: the stack of pieces to kick up (0x687EB0, -1 the end;
/// [gp+0x8F4] its top), the place kicked from (0x687EF0), per kick place (KICKS) its frames left (0x687F00) and side
/// (0x687FF0), per group (KICKS +0xC) its frames (0x687FE0), the fighters' four points the frame before (0x687F30),
/// [gp+0x8F1] the pieces put on the stack this frame, [gp+0x8F8] / [gp+0x8F9] the pieces' mode (1 up) now / before,
/// [gp+0x8FA] the frames the fall shakes ([650818] / [650819] 1 then), [gp+0x8FC] / [gp+0x8FD].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pieces {
    pub p: [Piece; 60],
    pub stack: [i8; 64],
    pub top: u8,
    pub from: [f32; 4],
    pub kicks: [u8; 46],
    pub kick_side: [i8; 46],
    pub groups: [u8; 11],
    pub was: [[[f32; 4]; 4]; 2],
    pub x8f1: u8,
    pub x8f8: u8,
    pub x8f9: u8,
    pub x8fa: u8,
    pub x8fc: u8,
    pub x8fd: u8,
    pub shake: [u8; 2],
}

impl Default for Pieces {
    /// The stage's load (0x339F70): every piece below the floor (y -1, +0x38 1), the stack empty, no kicks, the
    /// groups' sides -1. shortcut: the load's random places (0x33A078 on each piece: 60 x 9.. random numbers) are
    /// not drawn; the pieces are all put again before they show.
    fn default() -> Pieces {
        let piece = Piece { at: [0.0, -1.0, 0.0], falls: 1, ..Piece::default() };
        let mut kick_side = [0; 46];
        kick_side[..11].fill(-1);
        Pieces {
            p: [piece; 60],
            stack: [-1; 64],
            top: 0,
            from: [0.0; 4],
            kicks: [0; 46],
            kick_side,
            groups: [0; 11],
            was: [[[0.0; 4]; 4]; 2],
            x8f1: 0,
            x8f8: 0,
            x8f9: 0,
            x8fa: 0,
            x8fc: 0,
            x8fd: 0,
            shake: [0; 2],
        }
    }
}

/// Stage 19's places a fighter's point kicks the pieces up from (0x5E9E50: x, y, z, the group in 0x687FE0).
const KICKS: [[u32; 4]; 46] = [
    [0xC0D03958, 0x402BA5E4, 0xC1BDC083, 0x41100000],
    [0xC0EF3333, 0x408CFDF4, 0xC1C7E354, 0x00000000],
    [0xC114CCCD, 0x40AF22D1, 0xC1B6DB23, 0x40C00000],
    [0xC11A3D71, 0x40A9FBE7, 0xC1B2126F, 0x40C00000],
    [0xC1072B02, 0x4047DF3B, 0xC1B26042, 0x40E00000],
    [0xC0C8F5C3, 0x400E3540, 0xC1BB6E98, 0x41100000],
    [0xC0AEB021, 0x401F6C8C, 0xC1BEE560, 0x41100000],
    [0xC08472B0, 0x40428F5C, 0xC1C1147B, 0x41200000],
    [0xC1131687, 0x40988312, 0xC1B247AE, 0x40C00000],
    [0xC100D4FE, 0x408E872B, 0xC1C48F5C, 0x00000000],
    [0xC10AED91, 0x408D374C, 0xC1C174BC, 0x00000000],
    [0xC10F851F, 0x40A05A1D, 0xC1BCA5E3, 0x00000000],
    [0xC0F1C28F, 0x409F3333, 0xC1C44189, 0x00000000],
    [0xC1008B44, 0x409F3333, 0xC1C06C8B, 0x00000000],
    [0xC10926E9, 0x409F3333, 0xC1BE3958, 0x00000000],
    [0xC11E8F5C, 0x40820418, 0xC1B62D0E, 0x40000000],
    [0xC1140000, 0x4064DD2F, 0xC1B13333, 0x40E00000],
    [0xC11EF9DB, 0x4043E76D, 0xC1B1CAC1, 0x40A00000],
    [0xC11B5810, 0x40190625, 0xC1AC3B64, 0x40A00000],
    [0xC119020C, 0x403A3D70, 0xC1B4C28F, 0x40A00000],
    [0xC12378D5, 0x40163540, 0xC1A922D1, 0x40A00000],
    [0xC114ED91, 0x4015A1CB, 0xC1AECCCD, 0x40A00000],
    [0xC12126E9, 0x40980000, 0xC1ACB021, 0x40C00000],
    [0xC1180419, 0x40974396, 0xC1AEF7CF, 0x40C00000],
    [0xC10EB021, 0x409DA9FC, 0xC1B49BA6, 0x40C00000],
    [0xC10D3F7D, 0x40701062, 0xC1B5851F, 0x40E00000],
    [0xC10CED91, 0x405A6E98, 0xC1B1F3B6, 0x40E00000],
    [0xC0FDFBE7, 0x4059DB23, 0xC1BAEF9E, 0x40E00000],
    [0xC104E560, 0x40547AE1, 0xC1B70A3D, 0x40E00000],
    [0xC10DCED9, 0x4039A9FC, 0xC1ADF7CF, 0x40E00000],
    [0xC105851F, 0x40283127, 0xC1AE6666, 0x40E00000],
    [0xC0FE8F5C, 0x402B3333, 0xC1B36042, 0x40E00000],
    [0xC0F0CCCD, 0x402F4BC6, 0xC1B749BA, 0x40E00000],
    [0xC0F40831, 0x406A7EFA, 0xC1BED70A, 0x41000000],
    [0xC0D9C28F, 0x4066147B, 0xC1C1F1AA, 0x41000000],
    [0xC0D420C5, 0x40451EB8, 0xC1BEE148, 0x41000000],
    [0xC0E89BA6, 0x40498937, 0xC1BCAC08, 0x41000000],
    [0xC0B049BA, 0x40075C29, 0xC1BCCAC1, 0x41100000],
    [0xC0DC9BA6, 0x4022B021, 0xC1BBF9DB, 0x41100000],
    [0xC0BE3D71, 0x4029374C, 0xC1BEDD2F, 0x41100000],
    [0xC0A1F3B6, 0x4029374C, 0xC1C12B02, 0x41100000],
    [0xC0A451EC, 0x404B3333, 0xC1BE978D, 0x41200000],
    [0xC08E0419, 0x403B645A, 0xC1BF5604, 0x41200000],
    [0xC06B645A, 0x40428F5C, 0xC1C28312, 0x41200000],
    [0xC0C27EFA, 0x4056872B, 0xC1BE9FBE, 0x41200000],
    [0xC099B22D, 0x4000D4FE, 0xC1BE374C, 0x41100000],
];

impl Default for Fences {
    /// The stage's load (0x3351A0: 0x338688, the zone before 0xFF).
    fn default() -> Fences {
        Fences {
            obj: [0; 24],
            rec: [1; 24],
            order: [0; 24],
            zone: [0, 0xFF],
            state: 0,
            timer: 0,
            last: -1,
            count: 0,
            both: 0,
            was: [0; 2],
            fall: [0; 2],
            at: [0.0; 3],
            falls: [0; 24],
            pieces: Pieces::default(),
        }
    }
}

/// Stage 19's fences' places (x, z; 0x5EBFF0, 16 bytes apart; their y all 1.2).
pub(super) const FENCE_Y: f32 = f32::from_bits(0x3F99_999A);

pub(super) const FENCES: [[u32; 2]; 24] = [
    [0xC1366666, 0xC1880000],
    [0xC1366666, 0xC17CCCCD],
    [0xC1366666, 0xC169999A],
    [0xC1366666, 0xC1566666],
    [0xC1366666, 0xC1166666],
    [0xC1366666, 0xC1033333],
    [0xC1366666, 0xC0E00000],
    [0xC1366666, 0xC0B9999A],
    [0xC1033333, 0xC0266666],
    [0xC0E00000, 0xC0266666],
    [0xC0B9999A, 0xC0266666],
    [0xC0933333, 0xC0266666],
    [0xC0400000, 0xC0266666],
    [0xBFE66666, 0xC0266666],
    [0xBF19999A, 0xC0266666],
    [0x3F19999A, 0xC0266666],
    [0x40733333, 0xC0B9999A],
    [0x40733333, 0xC0E00000],
    [0x40733333, 0xC1033333],
    [0x40733333, 0xC1166666],
    [0x40733333, 0xC1566666],
    [0x40733333, 0xC169999A],
    [0x40733333, 0xC17CCCCD],
    [0x40733333, 0xC1880000],
];

/// Stage 19's fences drawn (0 / 1) per camera zone, 4 fences a byte (0x5EBFC0, 6 a zone).
const FENCE_ZONES: [u8; 48] = [0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0];

/// 0x338618: the standing fences' states the camera's zone `zone` shows (FENCE_ZONES).
pub fn fence_zones(zone: u8) -> [u8; 24] {
    std::array::from_fn(|i| FENCE_ZONES.get(usize::from(zone) * 6 + i / 4).copied().unwrap_or(0))
}

/// Stage 19's task 0x335208, its parts that keep state or take random numbers, in its order: 0x335378 (out of the
/// replay unless paused 0x338AA8, then the record's +0x32.. (the fences' bytes), +0x4A ([64E32D] | the falls << 4 / << 6)),
/// 0x338F08, 0x3354D8 (a new round [64E4CE] puts the broken fences down), 0x335548, 0x3355B0 (the camera's zone).
/// The replay's part 0x335440 (nineteen_replay); 0x338160 the pieces on the lower floor (with [64E32D]). shortcut:
/// the fences' fall (0x339D68, 0x339158), the lights (0x339840 / 0x3397F0), the sounds and the draws are not ported.
fn nineteen(f: &mut Fight) {
    if f.e4e1 != 3 {
        if f.e452 == 0 {
            fence_break(f);
        }
        if f.e4df != 0 && f.e4df != 2 && f.e4e1 < 3 {
            let (s, e32d) = (f.s19, f.e32d);
            if let Some(r) = f.replay.newest_mut(f.e4e1, f.e2e2) {
                r.fence[..24].copy_from_slice(&s.rec);
                let v = (r.fence[24] & 0xF0) | e32d;
                let v = (v & 0xCF) | s.fall[0] << 4;
                r.fence[24] = (v & 0x3F) | s.fall[1] << 6;
            }
        }
        f.s19.pieces.x8f8 = 0;
    } else {
        nineteen_replay(f);
    }
    // 0x338F08
    let s = &mut f.s19;
    match s.state {
        0 if !matches!(f.e4e1, 3 | 4) => fences_reset(s),
        0 => {}
        1 => {
            // 0x338FC8: 32 pieces from the place broken (drawn: 3 floats and 4 randoms each); the sound 0x2B0928(6)
            for _ in 0..32 {
                (0..3).for_each(|_| _ = f.rng_f());
                (0..4).for_each(|_| _ = f.rand());
            }
            (f.s19.timer, f.s19.state) = (0x55, 2);
        }
        _ => {}
    }
    let s = &mut f.s19;
    if f.e4e1 != 3 && f.e452 == 0 && s.timer != 0 {
        s.timer -= 1;
        if s.timer == 0 {
            s.state = 3;
        }
    }
    // 0x3354D8 (shortcut: its 0x687040 halfwords, the falls' draw, are not kept)
    if s.was[0] != f.e4ce {
        for (o, n) in s.obj.iter_mut().zip(&mut s.falls).filter(|(o, _)| **o == 2) {
            (*o, *n) = (3, 0);
        }
    }
    // 0x335548 (the lights)
    (s.was[0], s.was[1]) = (f.e4ce, f.e32d);
    // 0x3355B0: 0x3384B0's zone of the camera's eye; a new one (0x338618) shows the standing fences by FENCE_ZONES
    let [x, _, z] = f.cam.e480;
    s.zone[0] = zone19(f.e313, x, z).unwrap_or(6);
    if s.zone[0] != s.zone[1] {
        for (i, o) in s.obj.iter_mut().enumerate() {
            if *o < 2 {
                *o = fence_zones(s.zone[0])[i];
            }
        }
    }
    s.zone[1] = s.zone[0];
    // 0x336F40 (the fences' draw): a broken one falls 0x54 frames, then lies down, its frames counted on (but paused).
    // shortcut: the replay modes 0xE / 0x11 (counted by the replay's speed) are not ported
    for (o, n) in s.obj.iter_mut().zip(&mut s.falls) {
        if *o == 2 && *n >= 0x54 {
            *o = 3;
        } else if *o == 2 && f.e452 == 0 {
            *n += 1;
            continue;
        }
        if *o == 3 && f.e452 == 0 {
            *n = n.wrapping_add(1);
        }
    }
    // 0x338160 (on the lower floor): the pieces
    if f.e32d != 0 {
        pieces(f);
    }
}

/// 0x335440 (the replay, [64E4E1] 3): [64E32D] from the played record's +0x4A; on its first frame in the modes 0xE /
/// 0x11 the fences from its +0x32.. (a standing one's falls 0). Then 0x3386D0: on its first frame the pieces loaded
/// again (0x339F70), no breaking; on the lower floor the falls from +0x4A (0x30BDC0: [650810 + p], [650818 + p] 1) and
/// [653268] whether played back; else a side breaking (+0x4B) breaks the fence nearest it (state 1); played back the
/// broken fences fall back (2 frames a frame) and stand again; the breaking's frames from +0x30; out of the modes 0xE
/// / 0x11 a fence broken again stands first (falls under 300); the fences' record bytes from +0x32.., the broken ones
/// (0) falling, [686E38] the last one's place. shortcut: the 0x687040 halfwords (the falls' draw) are not kept.
fn nineteen_replay(f: &mut Fight) {
    let Some(r) = f.replay.played().map(|r| (r.fence, r.stage)) else { return };
    let (rec, timer) = r;
    f.e32d = rec[24] & 0xF;
    let (first, keep) = (f.x081d != 3, matches!(f.e2e2, 0xE | 0x11));
    if keep && first {
        let s = &mut f.s19;
        for ((o, n), &b) in s.obj.iter_mut().zip(&mut s.falls).zip(&rec) {
            *o = b;
            if b < 2 {
                *n = 0;
            }
        }
    }
    if first {
        pieces_load(f);
        f.s19.state = 0;
    }
    let back = f.replay.f3fe != 0;
    let mut fell = false;
    if f.e32d != 0 {
        let p = if rec[24] >> 4 & 3 != 0 {
            Some(0)
        } else if rec[24] >> 6 != 0 {
            Some(1)
        } else {
            None
        };
        if let Some(p) = p {
            (f.s19.fall[p], f.s19.pieces.shake[p], fell) = (1, 1, true);
        }
        f.s19.pieces.x8f8 = u8::from(back);
    }
    let mut last = 0;
    if !back && !fell && matches!(rec[25], 1 | 2) {
        let at = f.sides[usize::from(rec[25] - 1)].pos;
        let mut best = 100000.0f32;
        for (i, w) in FENCES.iter().enumerate() {
            // 0x3796B8
            let (dx, dz) = (f32::from_bits(w[0]) - at[0], f32::from_bits(w[1]) - at[2]);
            let d = (dx * dx + dz * dz).sqrt();
            if d < best {
                (best, last) = (d, i);
            }
        }
        f.s19.state = 1;
    }
    let s = &mut f.s19;
    if back {
        s.state = 0;
        for n in &mut s.falls {
            if *n as i32 > 0 {
                *n = n.wrapping_sub(2);
            }
        }
        for (o, n) in s.obj.iter_mut().zip(&mut s.falls) {
            if *o == 2 && *n as i32 <= 0 {
                (*o, *n) = (0, 0);
            }
        }
    }
    s.timer = timer;
    for i in 0..24 {
        if !keep && s.rec[i] != 0 && s.obj[i] >= 2 && (s.falls[i] as i32) < 0x12C {
            (s.obj[i], s.falls[i]) = (0, 0);
        }
        s.rec[i] = rec[i];
        if rec[i] == 0 {
            (s.obj[i], last) = (2, i);
        }
    }
    s.at = [f32::from_bits(FENCES[last][0]), FENCE_Y, f32::from_bits(FENCES[last][1])];
}

/// 0x339F70: the pieces loaded: each put again (0x33A078) below the floor (y -1, +0x38 1), the stack empty (but its
/// first), no kicks, the groups' sides -1.
fn pieces_load(f: &mut Fight) {
    for i in 0..60 {
        piece_put(f, i);
        let q = &mut f.s19.pieces.p[i];
        (q.at[1], q.falls) = (-1.0, 1);
    }
    let k = &mut f.s19.pieces;
    k.stack[1..=0x3D].fill(-1);
    (k.x8f1, k.top, k.x8fa, k.x8f8, k.x8f9, k.kicks) = (0, 0, 0, 0, 0, [0; 46]);
    k.kick_side[..11].fill(-1);
}

/// 0x33A598: stage 19's pieces' frame: the kicks (0x33AB90); unless paused each piece below the floor put again (the
/// first 11 at once by 0x33A078, the others onto the stack, 0x33B458) or stepped (0x33A4C0); the fall's shake counted
/// down; each turning piece's angles turned by random numbers (but paused); its mode kept. shortcut: the draws (the
/// places between, 0x378E68..) and the sounds near the camera (0x2A9308 within 1.5) are not ported.
fn pieces(f: &mut Fight) {
    kicks(f);
    let paused = f.e452 != 0;
    f.s19.pieces.x8f1 = 0;
    for i in 0..60 {
        if f.s19.pieces.p[i].at[1] < 0.0 {
            if i < 11 {
                piece_put(f, i);
            } else {
                let k = &mut f.s19.pieces;
                k.x8f1 = k.x8f1.wrapping_add(1);
                if !k.stack.iter().take(60).any(|&n| usize::try_from(n) == Ok(i)) {
                    if let Some(n) = k.stack.get_mut(usize::from(k.top)) {
                        *n = i as i8;
                    }
                    k.top = k.top.wrapping_add(1);
                }
            }
        } else if !paused {
            piece_step(f, i);
        }
    }
    let k = &mut f.s19.pieces;
    if k.x8fa != 0 {
        (k.x8fa, k.shake) = (k.x8fa - 1, [1, 1]);
    } else {
        k.shake = [0, 0];
    }
    if !paused {
        for i in 0..60 {
            let turn = f.s19.pieces.p[i].turn;
            if matches!(turn, 1 | 2) {
                for j in [1, 0, 2] {
                    let r = u32::from(f.rand() & 0xFFF);
                    let a = &mut f.s19.pieces.p[i].rot[j];
                    *a = if turn == 1 { a.wrapping_add(r) } else { a.wrapping_sub(r) } & 0xFFFF;
                }
            }
        }
    }
    let k = &mut f.s19.pieces;
    k.x8f9 = k.x8f8;
}

/// 0x33AB90: the pieces kicked: on a side's fall onto the lower floor ([650810] / [650811]) the stacked pieces put
/// again (all with [gp+0x8FC] < 4 and [gp+0x8FD] < 11, else the last 30), the shake 20 frames, every group 0x28; a
/// fighter's point (0x33B070) at a kick place with no frames left kicks the last 10 stacked pieces up from it at 4x
/// the point's move (0x33B240; 0x33A138), the place 0x28 frames; its group (0x33B430) 0x28 when 0; the points kept
/// (0x33B3C0); unless paused the frames counted down. shortcut: the sounds (0x2B0928 0x4000 / 0x4001) are not ported.
fn kicks(f: &mut Fight) {
    let s = &mut f.s19;
    if s.fall[0] == 1 || s.fall[1] == 1 {
        let k = &mut s.pieces;
        let n = k.stack.iter().take_while(|&&n| n != -1).count();
        let order: Vec<usize> = if k.x8fc < 4 && k.x8fd < 11 { (0..n).collect() } else { (n - n.min(30)..n).rev().collect() };
        for j in order {
            let i = f.s19.pieces.stack[j];
            f.s19.pieces.stack[j] = -1;
            if let Ok(i) = usize::try_from(i) {
                if i < 60 {
                    piece_put(f, i);
                }
            }
        }
        let k = &mut f.s19.pieces;
        (k.top, k.x8fa, k.groups) = (0, 20, [0x28; 11]);
        f.s19.fall = [0, 0];
    }
    if let Some((side, point, place)) = kick_place(f) {
        let row = KICKS[place];
        if f.s19.pieces.kicks[place] == 0 {
            let k = &mut f.s19.pieces;
            let slot = match point {
                1 => 1,
                3 => 2,
                9 => 3,
                _ => 0,
            };
            let now = f.sides[side].sk.joints[[0, 1, 3, 9][slot]];
            let was = k.was[side][slot];
            let v: [f32; 3] = std::array::from_fn(|j| (now[j] - was[j]) * 4.0);
            k.kick_side[place] = if 0.0 < v[1] { -1 } else { 1 };
            k.from = row.map(f32::from_bits);
            let n = k.stack.iter().take_while(|&&n| n != -1).count();
            for j in (n - n.min(10)..n).rev() {
                let i = f.s19.pieces.stack[j];
                f.s19.pieces.stack[j] = -1;
                if let Ok(i) = usize::try_from(i) {
                    if i < 60 {
                        f.s19.pieces.p[i].falls = 0;
                        piece_kick(f, i, v);
                    }
                }
            }
            let k = &mut f.s19.pieces;
            (k.kicks[place], k.top) = (0x28, 0);
        }
        // 0x33B430
        if let Some(g) = f.s19.pieces.groups.get_mut(f32::from_bits(row[3]) as usize) {
            if *g == 0 {
                *g = 0x28;
            }
        }
    }
    for p in 0..2 {
        let j = f.sides[p].sk.joints;
        f.s19.pieces.was[p] = [j[0], j[1], j[3], j[9]];
    }
    if f.e452 == 0 {
        let k = &mut f.s19.pieces;
        k.kicks.iter_mut().chain(k.groups.iter_mut()).filter(|n| **n != 0).for_each(|n| *n -= 1);
    }
}

/// 0x33B070: the first of side 0's then 1's points 1, 0, 3, 9 (0x48F2E0) within 0.2 [64C570] of a kick place (by
/// place, then point): (side, point, place).
fn kick_place(f: &Fight) -> Option<(usize, usize, usize)> {
    let near = f32::from_bits(0x3E4C_CCCD);
    for (side, s) in f.sides.iter().enumerate() {
        let j = s.sk.joints;
        for (place, row) in KICKS.iter().enumerate() {
            for point in [1, 0, 3, 9] {
                // 0x28D760
                let v: [f32; 3] = std::array::from_fn(|i| f32::from_bits(row[i]) - j[point][i]);
                if madd(madd(v[0] * v[0], v[1], v[1]), v[2], v[2]).abs().sqrt() < near {
                    return Some((side, point, place));
                }
            }
        }
    }
    None
}

/// 0x33A078: piece `i` put again high over the lower floor (x -9.2 + 9 (r - 0.5), y 3 + 2r, z -24.7 + 3.5r; its
/// angles random), then aimed (0x33A1D0).
fn piece_put(f: &mut Fight, i: usize) {
    let x = (f.rng_f() - 0.5) * 9.0 + f32::from_bits(0xC113_3333);
    let y = f.rng_f() * 2.0 + 3.0;
    let z = f.rng_f() * 3.5 + f32::from_bits(0xC1C5_999A);
    let x20 = u32::from(f.rand());
    let rot = [f.rand(), f.rand(), f.rand()].map(u32::from);
    let q = &mut f.s19.pieces.p[i];
    (q.at, q.x20, q.rot) = ([x, y, z], x20, rot);
    piece_aim(f, i);
}

/// 0x33A138 (with 0x33A3E8): piece `i` kicked up from the place 0x687EF0 (angles random) along `v` by a random part
/// of it a coordinate, in 30..49 frames.
fn piece_kick(f: &mut Fight, i: usize, v: [f32; 3]) {
    let from = f.s19.pieces.from;
    let x20 = u32::from(f.rand());
    let rot = [f.rand(), f.rand(), f.rand()].map(u32::from);
    let turn = piece_turn(f, i);
    let to: [f32; 3] = std::array::from_fn(|j| from[j] + v[j] * f.rng_f());
    let n = (f.rand() % 20 + 30) as u8;
    let q = &mut f.s19.pieces.p[i];
    (q.at, q.x20, q.rot, q.turn, q.to, q.frames, q.left) = ([from[0], from[1], from[2]], x20, rot, turn, to, n, n);
}

/// 0x33A1D0's and 0x33A3E8's turn: a turning piece any of 0..2, a still one 0 or 2.
fn piece_turn(f: &mut Fight, i: usize) -> u8 {
    let r = f.rand();
    if f.s19.pieces.p[i].turn != 0 {
        (r % 3) as u8
    } else {
        (r & 2) as u8
    }
}

/// 0x33A1D0: piece `i`'s next place: down (mode [gp+0x8F8] 0) or up, turning ones farther (0x64C548..), in 10..14
/// frames; its size 45 + 50 (r - 0.5).
fn piece_aim(f: &mut Fight, i: usize) {
    let k = |w: u32| f32::from_bits(w);
    let turn = piece_turn(f, i);
    f.s19.pieces.p[i].turn = turn;
    let [x, y, z] = f.s19.pieces.p[i].at;
    let up = f.s19.pieces.x8f8 != 0;
    let (wide, to_x, to_y) = match (up, turn != 0) {
        (false, true) => {
            let w = k(0x3E4C_CCCD);
            let tx = x + (f.rng_f() - 0.5) * w;
            (w, tx, y - f.rng_f() * k(0x3E19_999A) - k(0x3D4C_CCCD))
        }
        (false, false) => {
            let w = k(0x3D4C_CCCD);
            let tx = x + (f.rng_f() - 0.5) * w;
            (w, tx, y - k(0x3E19_999A))
        }
        (true, true) => {
            let w = k(0x3E4C_CCCD);
            let tx = x + (f.rng_f() - 0.5) * w;
            (w, tx, y + f.rng_f() * k(0x3E19_999A) + k(0x3D4C_CCCD))
        }
        (true, false) => {
            let w = k(0x3D4C_CCCD);
            let tx = x + (f.rng_f() - 0.5) * w;
            (w, tx, y + k(0x3E19_999A))
        }
    };
    let to_z = z + (f.rng_f() - 0.5) * wide;
    let n = (f.rand() % 5 + 10) as u8;
    let c = f32::from(n) + 0.5;
    let x34 = (f.rng_f() - 0.5) * 50.0 + 45.0;
    let q = &mut f.s19.pieces.p[i];
    (q.to, q.frames, q.left, q.x24, q.x34) = ([to_x, to_y, to_z], n, n, c * c * c, x34);
}

/// 0x33A4C0: piece `i`'s frame: its frames counted down; at their end (or with the mode before [gp+0x8F9] 1) at its
/// next place and aimed again (a kicked one then falls: +0x38 1). Kicked up in mode 1: with the mode before 0 aimed
/// again in place.
fn piece_step(f: &mut Fight, i: usize) {
    let (up, was) = (f.s19.pieces.x8f8 != 0, f.s19.pieces.x8f9);
    let q = &mut f.s19.pieces.p[i];
    let n = q.left;
    if q.falls == 0 {
        q.falls = u8::from(n == 0 || was == 1);
        if q.falls == 0 {
            q.left = n - 1;
            return;
        }
        q.at = q.to;
    } else if !up {
        if n != 0 && was != 1 {
            q.left = n - 1;
            return;
        }
        q.at = q.to;
    } else {
        if n != 0 && was != 0 {
            q.left = n - 1;
            return;
        }
        if was != 0 {
            q.at = q.to;
        }
    }
    piece_aim(f, i);
}

/// 0x338688: no fence broken this frame, no breaking.
fn fences_reset(s: &mut Fences) {
    (s.state, s.timer, s.rec, s.last) = (0, 0, [1; 24], -1);
}

/// 0x338AA8: a side held by a danger wall (+0x40 4, side 0 first) breaks the fence nearest it, and the one before it
/// too when that was within 0.4 as near (not across the corner at 12); its side + 1 into the record's +0x4B, the
/// breaking's frames left into +0x30. Not on the lower floor while a side falls.
fn fence_break(f: &mut Fight) {
    let s = f.s19;
    if f.e32d != 0 && (s.fall[0] == 1 || s.fall[1] == 1) {
        return;
    }
    if f.e4e1 == 4 && f.x081d != 4 && s.timer == 0 {
        f.s19.state = 3;
    }
    if f.e4e1 == 0 && f.x081d != 0 {
        (f.s19.state, f.s19.timer) = (0, 0);
    }
    let rec = f.e4df != 0 && f.e4df != 2 && f.e4e1 < 3;
    let side = f.sides.iter().position(|s| s.b40 == 4);
    let timer = f.s19.timer;
    if let (true, Some(r)) = (rec, f.replay.newest_mut(f.e4e1, f.e2e2)) {
        r.stage = timer;
        r.fence[25] = side.map_or(0, |p| p as u8 + 1);
    }
    let Some(p) = side else { return };
    let at = f.sides[p].pos;
    let (mut best, mut near, mut second, mut close) = (100000.0f32, 0usize, -1i32, false);
    for (i, w) in FENCES.iter().enumerate() {
        // 0x3796B8
        let (dx, dz) = (f32::from_bits(w[0]) - at[0], f32::from_bits(w[1]) - at[2]);
        let d = (dx * dx + dz * dz).sqrt();
        if d < best {
            if !(0.4 < best - d) {
                (second, close) = (near as i32, true);
            }
            (best, near) = (d, i);
        }
    }
    let s = &mut f.s19;
    fences_reset(s);
    s.both = 0;
    let hit = |s: &mut Fences, i: usize, both: u8| {
        s.at = [f32::from_bits(FENCES[i][0]), FENCE_Y, f32::from_bits(FENCES[i][1])];
        if s.obj[i] < 2 {
            s.count = s.count.wrapping_add(1);
            (s.order[i], s.obj[i], s.state, s.rec[i], s.last, s.both) = (s.count, 2, 1, 0, i as i8, both);
        }
    };
    hit(s, near, 0);
    if close && second >= 0 && near as i32 - second == 1 && near != 12 {
        hit(s, second as usize, 1);
    }
}

/// Stage 37's fire (task 0x35BFC8, its state 0x692520): +0x4C the frames (unless paused), +0x44 the flicker, +0x50
/// the glow's scroll, `was` +0x54 / +0x55 and +0x56 / +0x57 per side the +0x61 and 0x2C76E8 the frame before (0xFF / 0
/// with +0x53 0), +0x58 [64E4E1] the frame before; the fighters' burns 0x693030 (+4 the frames left, -1 none; +6 their
/// count), the 48 sparks 0x693150 (0x3C apart: +0x30 the frames left, -1 free; +0x3A whose: 0 the rails', 1 / 2 a
/// side's), the 12 flames 0x693CE0 (0x60 apart: +0x50 the frames left) and the blast 0x694160 (+0 its frames, -1
/// none; +4 the place it faces; +8 the frames since the last). shortcut: the sparks' and flames' places, sizes and
/// frames (for the draws) are not kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fire {
    pub frames: i32,
    pub flicker: f32,
    pub glow: f32,
    pub was: [u8; 5],
    pub burn: [(i16, i16); 2],
    pub sparks: [(i16, u8); 48],
    pub flames: [i16; 12],
    pub blast: [i32; 3],
}

impl Default for Fire {
    /// The stage's load 0x35BDB8 (0x35D9B0, 0x35DFD0, 0x35F1E0, 0x35EE78), the burns' count [64E3D0] left to round::start.
    fn default() -> Fire {
        Fire { frames: 0, flicker: 0.0, glow: 0.0, was: [0xFF, 0xFF, 0, 0, 0xFF], burn: [(-1, 0); 2], sparks: [(-1, 0); 48], flames: [-1; 12], blast: [-1, 0, 0] }
    }
}

/// Stage 37's 8 places a blast faces (0x5F6090, 16 bytes apart).
const BLASTS: [[u32; 3]; 8] = [
    [0xC18E0000, 0x41846665, 0xC22B851E],
    [0xC22B7CCC, 0x41846665, 0xC18E2821],
    [0xC22B851B, 0x41846665, 0x418DFFF9],
    [0xC18E2822, 0x41846665, 0x422B7CC8],
    [0x418DFFF3, 0x41846665, 0x422B8519],
    [0x422B7CC4, 0x41846665, 0x418E2821],
    [0x422B8516, 0x41846665, 0xC18DFFEC],
    [0x418E2822, 0x41846665, 0xC22B7CBF],
];

/// 0x35E098 / 0x35EEB0: the first free slot (life < 0), else with `force` the first with the fewest frames left.
fn slot<T>(v: &[T], life: impl Fn(&T) -> i32, force: bool) -> Option<usize> {
    let free = v.iter().position(|x| life(x) < 0);
    if free.is_some() || !force {
        return free;
    }
    let mut best = (i32::MAX, None);
    for (i, x) in v.iter().enumerate() {
        if life(x) < best.0 {
            best = (life(x), Some(i));
        }
    }
    best.1
}

/// 0x35E130: two sparks' rails of one in 16 (a rand % 3 each), a half second, two rands for the draws.
fn rail_spark(f: &mut Fight, s: &mut Fire, force: bool) {
    if f.e452 != 0 {
        return;
    }
    let Some(i) = slot(&s.sparks, |x| i32::from(x.0), force) else { return };
    f.rand();
    f.rand();
    s.sparks[i] = (i16::from(f.e3d0 >> 1), 0);
    f.rand();
    f.rand();
}

/// Stage 37's task 0x35BFC8, its parts that keep state or take random numbers, in its order: unless paused the frames,
/// 0x35E350 (a fighter at +0x40 4 or +0x63 2 sparks from the nearest rail and itself), 0x35F250 (a blast: 1 in 256
/// frames past 5 seconds, none burning; facing the place most ahead of the camera; in replays from the record's
/// +0x38 / +0x39), 0x35F600 (its 48 sparks and 12 flames at its start, then its frames); 0x35FFE0 (a float while it
/// burns); unless paused 0x35E2C0 (a rail spark 1 frame in 4 when none blasts), 0x35D2B0, 0x35D820, 0x35DA40 (two
/// floats a burn); a side's +0x61 changing ends its sparks and burn, the phase turning 0 / 3, a jump back or a side's
/// 0x2C76E8 changing all; then the sparks and flames age (0x35E788, 0x35EF48). shortcut: [4898F0] (+0x64), the
/// fighters' weights 0x2470C8 (+0x63, taken as below 4: all 48 sparks and 12 flames), [64E4DF] 2 with [64E4F4] 1,
/// the sounds (0x35C6C0, 0x2B0928), the lights (0x35FFE0 / 0x3601F0) and the draws are not ported.
fn thirty_seven(f: &mut Fight) {
    let mut s = f.s37;
    let paused = f.e452 != 0;
    let fps = i32::from(f.e3d0);
    // a blast's frames (1.5 seconds)
    let start = (3 * fps) >> 1;
    if !paused {
        s.frames += 1;
    }
    let now: [(u8, u8); 2] = std::array::from_fn(|p| if f.sides[p].b53 != 0 { (u8::from(doa2::skeleton::story_hold(f, p)), f.sides[p].b61) } else { (0, 0xFF) });
    if !paused {
        // 0x35E350
        let skip = f.ef60 != 0 || f.e4df == 0 || f.e4e1 == 3 && (f.replay.f3fd == 0 || f.replay.f3fe != 0);
        for p in 0..2 {
            if skip || f.sides[p].b40 != 4 && f.sides[p].b63 != 2 {
                continue;
            }
            // (the nearest rail by 0x28D760 picks the sparks' places: not kept)
            rail_spark(f, &mut s, true);
            rail_spark(f, &mut s, true);
            let n = (f32::from(f.e3d0) * 0.75) as i32 as i16;
            s.burn[p] = (n, n);
            for _ in 0..6 {
                let Some(i) = slot(&s.sparks, |x| i32::from(x.0), true) else { break };
                f.rand();
                f.rng_f();
                f.rng_f();
                s.sparks[i] = (n, 1 + p as u8);
                f.rand();
                f.rand();
            }
        }
        // 0x35F250
        if f.e4e1 == 3 {
            let rec = f.replay.played().map(|r| r.fire);
            if let Some(r) = rec.filter(|r| r[0] != 0 && f.replay.f3fe == 0 && f.replay.f400 == 0 && f.replay.f3fd != 0) {
                if s.blast[0] < 0 && s.blast[2] >= 3 * fps {
                    s.blast = [start, i32::from(r[1] as i8), 0];
                }
            }
        } else {
            let record = !matches!(f.e4df, 0 | 2) && f.e4e1 < 3;
            if record {
                if let Some(r) = f.replay.newest_mut(f.e4e1, f.e2e2) {
                    r.fire = [0, 0];
                }
            }
            if s.frames >= 5 * fps && !matches!(f.e4e1, 0 | 4) && f.e4df == 1 && s.burn[0].0 < 0 && s.burn[1].0 < 0 {
                if 4.0 < f.cam.e490[1] {
                    f.rand();
                }
                if f.rand() & 0xFF == 0 && s.blast[0] < 0 && s.blast[2] >= 3 * fps {
                    let (eye, to) = (f.cam.e480, f.cam.e490);
                    let aim: [f32; 3] = std::array::from_fn(|k| to[k] - eye[k]);
                    s.blast = [start, 0, 0];
                    let mut best = 0.0;
                    for (i, b) in BLASTS.iter().enumerate() {
                        let d: [f32; 3] = std::array::from_fn(|k| f32::from_bits(b[k]) - eye[k]);
                        let dot = aim[0] * d[0] + aim[1] * d[1] + aim[2] * d[2];
                        if best < dot {
                            (s.blast[1], best) = (i as i32, dot);
                        }
                    }
                    if record {
                        if let Some(r) = f.replay.newest_mut(f.e4e1, f.e2e2) {
                            r.fire = [1, s.blast[1] as u8];
                        }
                    }
                }
            }
        }
        // 0x35F600
        s.blast[2] += 1;
        if s.blast[0] >= 0 && s.blast[1] >= 0 {
            if s.blast[0] == start {
                s.sparks.iter_mut().filter(|x| x.1 == 0).for_each(|x| x.0 = -1);
                for _ in 0..48 {
                    let Some(i) = slot(&s.sparks, |x| i32::from(x.0), true) else { break };
                    s.sparks[i] = (i16::from(f.e3d0), 0);
                    f.rand();
                    f.rand();
                }
                // the three rings of 4 flames: 3, 4 and 4 floats each
                for floats in [3, 3, 4] {
                    for _ in 0..4 {
                        let Some(i) = slot(&s.flames, |x| i32::from(*x), false) else { break };
                        (0..floats).for_each(|_| _ = f.rng_f());
                        s.flames[i] = (3 * fps / 4) as i16;
                        f.rand();
                        f.rand();
                    }
                }
            }
            s.blast[0] -= 1;
        }
    }
    // 0x35FFE0
    if s.frames >= 5 * fps && s.blast[0] > 0 && !paused {
        f.rng_f();
    }
    if !paused {
        // 0x35E2C0
        if !matches!(f.e4e1, 0 | 4) && s.blast[0] < 0 && f.rand() & 3 == 0 {
            f.rand();
            rail_spark(f, &mut s, false);
        }
        // 0x35D2B0: the glow's scroll
        s.glow -= f32::from_bits(0x3D4CCCCD);
        if s.glow < -4.0 {
            s.glow += 8.0;
        }
        // 0x35D820: the flicker lit 1 frame in 128, out while a blast burns
        if f.rand() & 0x7F == 0 {
            s.flicker = 1.0;
        }
        if 0.0 < s.flicker {
            s.flicker -= f32::from_bits(0x3D4CCCCD);
        }
        if s.blast[0] >= 0 {
            s.flicker = 0.0;
        }
        // 0x35DA40
        for b in &mut s.burn {
            if b.0 >= 0 {
                f.rng_f();
                f.rng_f();
                b.0 -= 1;
            }
        }
    }
    for p in 0..2 {
        if now[p].1 != s.was[p] {
            off(&mut s, p);
        }
    }
    let phase = f.e4e1;
    if phase != s.was[4] && matches!(phase, 0 | 3) || phase == 3 && f.replay.f400 != 0 || now[0].0 != s.was[2] || now[1].0 != s.was[3] {
        // 0x35D9B0, 0x35DFD0
        s.burn = [(-1, i16::from(f.e3d0)); 2];
        s.sparks.iter_mut().for_each(|x| *x = (-1, 0));
    }
    if phase == 3 && f.replay.f3fe != 0 {
        off(&mut s, 0);
        off(&mut s, 1);
    }
    if !paused {
        s.sparks.iter_mut().filter(|x| x.0 >= 0).for_each(|x| x.0 -= 1);
        s.flames.iter_mut().filter(|x| **x >= 0).for_each(|x| *x -= 1);
    }
    s.was = [now[0].1, now[1].1, now[0].0, now[1].0, phase];
    f.s37 = s;
}

/// 0x35E010 / 0x35D9F0: side `p`'s sparks and burn end.
fn off(s: &mut Fire, p: usize) {
    let whose = 1 + p as u8;
    s.sparks.iter_mut().filter(|x| x.1 == whose).for_each(|x| *x = (-1, 0));
    s.burn[p].0 = -1;
}

/// A stage 0 puff (0x40 bytes, 64 from [652FD4] (0x1C60000 in VS)): +0 / +4 / +8 its place, +0x10 / +0x14 / +0x18
/// its way (+0x10 falling 0.006 a frame), +0x24 a rand, +0x28 / +0x2C its sizes, +0x30 its age, +0x34 its place in the
/// list, +0x36 its kind (1, or 0: an older kind none ports make), +0x37 in use.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Puff {
    pub at: [f32; 3],
    pub way: [f32; 3],
    pub r: u32,
    pub size: [f32; 2],
    pub age: i32,
    pub list: i16,
    pub kind: i8,
    pub used: i8,
}

/// Stage 0's puffs: the 64, the list of those in use 0x66F1B0 (slots; [66F2B0] the last's place, -1 none), the
/// fighters' feet's waits 0x66F2B8 (5 a side, 0x14 apart), the 4 puffers 0x66F2E0 (0x20 apart: +0 / +4 / +8 the place,
/// +0x10 the frames to the next turn on / off, +0x14 to the next puff, +0x18 on) and [652FD8] the frames to the next
/// puff ahead of the camera. `held`: [652FD0 + p] the side's 0x2C76E8 in the last frame of phase 4.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puffs {
    pub puff: [Puff; 64],
    pub list: [u32; 64],
    pub last: i32,
    pub feet: [[i32; 5]; 2],
    pub puffer: [([f32; 3], i32, i32, i32); 4],
    pub wait: i16,
    pub held: [bool; 2],
}

impl Default for Puffs {
    /// 0x310268 (the stage's load): none in use, the puffers off for 120 frames.
    fn default() -> Puffs {
        Puffs { puff: [Puff::default(); 64], list: [0; 64], last: -1, feet: [[0; 5]; 2], puffer: [([0.0; 3], 0x78, 0, 0); 4], wait: 0, held: [false; 2] }
    }
}

impl Puffs {
    /// 0x310C98 (not forced): the first free puff, on the list's end.
    fn take(&mut self) -> Option<usize> {
        let i = self.puff.iter().position(|p| p.used == 0)?;
        self.last += 1;
        if let Some(l) = self.list.get_mut(self.last as usize) {
            *l = i as u32;
        }
        self.puff[i] = Puff { used: 1, list: self.last as i16, size: [0.75, 1.0], age: 0, r: 0, ..self.puff[i] };
        Some(i)
    }

    /// 0x310D90: puff `i` freed, the list's last moved to its place.
    fn free(&mut self, i: usize) {
        let at = self.puff[i].list;
        if !(0..0x40).contains(&at) || !(0..0x40).contains(&self.last) {
            return;
        }
        self.puff[i].used = 0;
        let q = self.list[self.last as usize];
        if let Some(p) = self.puff.get_mut(q as usize) {
            p.list = at;
        }
        self.last -= 1;
        self.list[at as usize] = q;
    }
}

/// 0x3103C8 (stage 0's puffs), unless paused: each fighter's feet and hands (bones 1, 3, 5, 9, 11) moving 0.01 or
/// more under 0.15 over a cell below 8 puff (then 3 frames' rest; a side stops at a full pool); the 4 puffers turn on
/// for 60 frames near the camera's target (2 random floats) or off for 2 x rand % 120, puffing every 4 frames
/// (freed again over a cell of 8 or more); every 8 frames a puff 4 ahead of the camera (3 random floats). Then the
/// puffs move and age (kind 1 to 45 frames, 0 to 36). shortcut: the flood's lift [652FC8] (0x311708) and its state
/// [66F160] (0x310E60) are taken as 0, as in a fight before its K.O.; port them with a trace through a K.O.
fn zero(f: &mut Fight, g: &Ground) {
    if f.e452 != 0 {
        return;
    }
    let mut s = f.s0;
    'side: for p in 0..2 {
        if f.sides[p].b53 == 0 {
            continue;
        }
        for (k, b) in [1, 3, 5, 9, 11].into_iter().enumerate() {
            let [now, was] = f.sides[p].sk.joints_was[b];
            s.feet[p][k] = (s.feet[p][k] - 1).max(0);
            if g.wall(now[0], now[2]).kind >= 8 {
                continue;
            }
            let ground = g.height(now[0], now[2]);
            let d = [now[0] - was[0], now[1] - was[1], now[2] - was[2]];
            let speed = madd(madd(d[0] * d[0], d[1], d[1]), d[2], d[2]).sqrt();
            // [64B9FC] 0.15, [64BA00] 0.01
            if !(now[1] - ground < 0.15 && 0.01 <= speed) || s.feet[p][k] > 0 {
                continue;
            }
            let Some(i) = s.take() else { continue 'side };
            let q = &mut s.puff[i];
            (q.kind, q.at, q.way, q.size[1]) = (1, [now[0], ground + 0.15, now[2]], [0.0, 0.001, 0.0], 0.75);
            q.r = f.rand().into();
            s.feet[p][k] = 3;
        }
    }
    for e in 0..4 {
        let u = &mut s.puffer[e];
        u.1 -= 1;
        if u.1 <= 0 {
            u.3 ^= 1;
            if u.3 != 0 {
                (u.2, u.1) = (4, 0x3C);
                let x = f.cam.e490[0] + f.rng_f() * 4.0 - 2.0;
                let z = f.cam.e490[2] + f.rng_f() * 4.0 - 2.0;
                // [64BA08] 0.15
                s.puffer[e].0 = [x, g.height(x, z) + 0.15, z];
            } else {
                u.1 = i32::from(f.rand() % 0x78) * 2;
            }
        }
        let u = s.puffer[e];
        if u.3 == 0 {
            continue;
        }
        s.puffer[e].2 -= 1;
        if s.puffer[e].2 > 0 {
            continue;
        }
        if let Some(i) = s.take() {
            let q = &mut s.puff[i];
            (q.kind, q.at, q.way, q.size[1]) = (1, u.0, [0.0, 0.001, 0.0], 0.75);
            q.r = f.rand().into();
            if f.ef60 != 0 || g.wall(u.0[0], u.0[2]).kind >= 8 {
                s.free(i);
            }
        }
        s.puffer[e].2 = 4;
    }
    s.wait = s.wait.wrapping_sub(1);
    if s.wait <= 0 {
        if let Some(i) = s.take() {
            let (eye, to) = (f.cam.e480, f.cam.e490);
            let a = doa2::chains::resize([to[0] - eye[0], 0.0, to[2] - eye[2], 0.0], 4.0);
            let mut x = a[0] + eye[0];
            let mut z = a[2] + eye[2];
            x += f.rng_f() * 2.0 + 1.5;
            z += f.rng_f() * 4.0 - 2.0;
            let y = g.height(x, z) + f.rng_f() * 2.0;
            let q = &mut s.puff[i];
            // [64BA10] 0.001, [64BA14] 0.3
            (q.kind, q.at, q.way) = (1, [x, y, z], [0.0, 0.001, 0.0]);
            q.r = f.rand().into();
            q.size = [0.3, 4.0];
            if g.wall(x + 1.0, z).kind >= 8 {
                s.free(i);
            }
        }
        s.wait = 8;
    }
    // 0x310A88: the list as it stands at each place (a freed puff's place takes the last's)
    for at in 0..=s.last.max(-1) {
        let Some(&i) = s.list.get(at as usize) else { break };
        let Some(q) = s.puff.get_mut(i as usize) else { continue };
        q.at = [q.at[0] + q.way[0], q.at[1] + q.way[1], q.at[2] + q.way[2]];
        // [64BA20] 0.006, [64BA24] 0.15
        q.way[0] -= 0.006;
        q.age += 1;
        let low = g.height(q.at[0], q.at[2]) + 0.15;
        if q.at[1] < low {
            q.at[1] = low;
        }
        if if q.kind == 0 { q.age / 2 >= 0x12 } else { q.age / 3 >= 0xF } {
            s.free(i as usize);
        }
    }
    f.s0 = s;
}

/// Stage 24's drifting bits (0x68D050 + 0x10 i): +0 / +1 the kinds (r % 5, r % 5 + 1), +2 its frames left (s8, -1
/// free), +3 a 0..3 cycle, the angles +4 / +6 turned by +8 / +0xA each frame, and +0xC / +0xE the drawn ones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drift {
    pub kind: [u8; 2],
    pub life: i8,
    pub frame: u8,
    pub turn: [i16; 2],
    pub spin: [i16; 2],
    pub drawn: [i16; 2],
}

/// Stage 24's task 0x344040: the water's splashes (its height [64C974] 1.4), then the drifting bits. shortcut: its
/// other parts with random numbers (0x346788's pieces 0x68D150 when a fighter is down, 0x3461D0 / 0x345F30 moving
/// them) are not ported; port them when a trace reaches them.
fn twenty_four(f: &mut Fight, g: &Ground) {
    // 0x345370 (on a K.O.'s replay going back): all free
    if f.e4e1 == 3 && f.replay.f3fe != 0 {
        f.s24.iter_mut().for_each(|d| d.life = -1);
    }
    if f.e452 == 0 {
        splashes(f, g, f32::from_bits(0x3FB3_3333));
    }
    // 0x345A70: one in 32 frames a free one comes (60 frames). shortcut: [64E4DF] 2 (not ported) with [64E4F4] 1
    // spawns none either
    if f.e452 == 0 && f.ef60 == 0 && f.e4df != 0 && f.rand() & 0x1F == 0 {
        if let Some(i) = f.s24.iter().position(|d| d.life < 0) {
            let frame = (f.rand() & 3) as u8;
            let k = (f.rand() % 5) as u8;
            let turn = [f.rand() as i16 - 0x4000, f.rand() as i16 - 0x4000];
            let spin = [(f.rand() % 0x2D8) as i16 - 0x16C, (f.rand() % 0x2D8) as i16 - 0x16C];
            f.s24[i] = Drift { kind: [k, k + 1], life: 0x3C, frame, turn, spin, drawn: f.s24[i].drawn };
        }
    }
    // 0x3453A8: the drawn angles a third and two thirds between +4 and +6; unless paused, past 15 frames left they
    // turn (bouncing off ±0x4000) and the drawn ones shake by 0x71C
    for i in 0..16 {
        let mut d = f.s24[i];
        if d.life < 0 {
            continue;
        }
        let gap = d.turn[1].wrapping_sub(d.turn[0]) as i32;
        d.drawn = [d.turn[0].wrapping_add((gap / 3) as i16), d.turn[0].wrapping_add((gap * 2 / 3) as i16)];
        if f.e452 != 0 {
            f.s24[i] = d;
            continue;
        }
        if d.life >= 0x10 {
            d.turn = [d.turn[0].wrapping_add(d.spin[0]), d.turn[1].wrapping_add(d.spin[1])];
            for k in d.drawn.iter_mut() {
                *k = k.wrapping_sub(0x38E).wrapping_add((f.rand() % 0x71C) as i16);
            }
            for k in 0..2 {
                if (0x4000 < d.turn[k] && 0 < d.spin[k]) || (d.turn[k] < -0x4000 && d.spin[k] < 0) {
                    d.spin[k] = d.spin[k].wrapping_neg();
                }
            }
            d.frame = (d.frame + 1) & 3;
        }
        d.life -= 1;
        f.s24[i] = d;
    }
}

/// Stage 31's task 0x34DCE4: a float for its draws, then 0x34E6F0's gusts: past 140 frames since the last, the wind
/// (0x30C800) rising through 0.0005 squared (in replays or the win pose ([64E4E1] 4) one frame in 30 instead) blows
/// every resting leaf up (six floats and a rand each: 64..133 frames). shortcut: the leaves' places (for the draws) are
/// not kept, and the replays' skip ([64EF60] with [64E35B] 0x4E / 0xC8 before [6533CC] 0x5BA) is not ported
fn thirty_one(f: &mut Fight) {
    f.rng_f();
    let w = wind(f, 0);
    let now = w[0] * w[0] + w[1] * w[1] + w[2] * w[2];
    if f.e452 != 0 {
        f.s31.1 = now;
        return;
    }
    f.s31.0 += 1;
    let gust = if f.ef60 != 0 || f.e4e1 == 4 {
        0x8D <= f.s31.0 && f.rand().is_multiple_of(30)
    } else {
        // [64CD70] 0.0005
        let k = f32::from_bits(0x3A03_126F);
        0x8D <= f.s31.0 && f.s31.1 < k && k < now
    };
    if gust {
        for i in 0..20 {
            if f.s31.2[i] == 0 {
                (0..6).for_each(|_| _ = f.rng_f());
                f.s31.2[i] = i32::from(f.rand() % 0x46) + 0x40;
            }
        }
        f.s31.0 = 0;
    }
    for l in f.s31.2.iter_mut().filter(|l| **l != 0) {
        *l -= 1;
    }
    f.s31.1 = now;
}

/// Stage 38's task 0x360790's state (the storm): its 6 bolts (0x5F7A60 + 0x20 i: +0x1C 1 striking, +0x14 its frames,
/// to 90), the flash of a bolt 3..5 (0x5F7B20: +0x1C 7 struck / 1 lit / 0, +0x14 its frames, +0x18 the bolt's yaw
/// (0x5F7A60 + 0x20 i + 0x18), +0x1E the bolt - 3), the flash's flicker [650A08] (0x2B4618), the 50-frame flip-book's
/// frame [5F7B46], the cycles [5F7B6C] (0..180) and [5F7B6E] (0..59), [5F7B64] (0..0x2AAB by 0x28), [5F7B60] (0..1 by
/// 0.0072), the intro's smoke 0x5F7B70 (+0xC on, +8 its frames, to 120) by [64E308] ([5F7B43] the one before, [5F7B4C]
/// its changes, [5F7B4E] the frames since).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Storm {
    pub bolts: [(u16, i32); 6],
    pub flash: (i16, i32, u32, i16),
    pub flicker: f32,
    pub flip: u16,
    pub cycle: i16,
    pub beat: i16,
    pub spin: i32,
    pub level: f32,
    pub smoke: (u32, u32),
    pub was_e308: u8,
    pub intro: [u16; 2],
    /// the splashes' pool 0x5E2830 (8 of 0x30: +0x14 in use, +0x16 its frames)
    pub splash: [(u16, i16); 8],
}

/// Stage 38/44 drawing state alongside the water. Nothing here drives the fighters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RigMotion {
    /// Elapsed ticks of the two cloud texture scrolls at 0x5F7B80 and 0x5F7B90.
    pub clouds: [u16; 2],
    /// Vertical offsets shared by the six arms (0x361090) and wheel sets (0x360A58).
    pub arm_y: f32,
    pub wheel_y: f32,
}

impl RigMotion {
    /// 0x3606B0 and 0x36D610 set the two V steps and the counters' reload values (period minus one).
    pub fn cloud_periods(stage: u8) -> [u16; 2] {
        if stage == 44 {
            [1440, 480]
        } else {
            [720, 240]
        }
    }

    /// 0x30B3F0 advances only V, resetting each layer to its original UVs on the last tick.
    /// Evaluate from elapsed ticks so a skipped draw or a replay seek needs no previous mesh.
    pub fn cloud_offsets(&self, stage: u8) -> [f32; 2] {
        let periods = Self::cloud_periods(stage);
        std::array::from_fn(|i| f32::from(self.clouds[i]) / f32::from(periods[i]))
    }
}

/// 0x360790's parts that keep state or take random numbers, in its order: 0x362028 (the smoke by the intro's side;
/// [5F7B40] the bolts' set: 1, all six), 0x361910 (the flash), 0x361B20 (the bolts, a random number for each one not
/// striking: 1 in 120 strikes), 0x361ED0 (the shake 2 at the cycle's 0x6A), 0x361090 and 0x360A58 (a float each).
/// shortcut: [5F7B40] 0 (bolts 3..5 only: a player's +0x53 and [64E3C7] set and the save's play records past 0x2470C8 /
/// 0x2471A0's limits) and the sounds (0x2B0928) are not ported; the water (0x30F580..) is crate::dead_or_alive::doa2::water's.
fn thirty_eight(f: &mut Fight, g: &Ground) {
    let s = &mut f.s38;
    if matches!(f.e308, 1 | 2) {
        if f.e308 != s.was_e308 {
            if s.intro[0] == 0 {
                s.smoke = (1, 0);
            }
            s.intro = [s.intro[0].wrapping_add(1), 0];
        }
        if s.intro[0] == 2 && s.intro[1] < 0x50 {
            s.smoke = (1, 0);
        }
        s.intro[1] = s.intro[1].wrapping_add(1);
    }
    s.was_e308 = f.e308;
    if f.e452 != 0 {
        return;
    }
    for (tick, period) in f.rig.clouds.iter_mut().zip(RigMotion::cloud_periods(f.e2e0)) {
        *tick = (*tick + 1) % period;
    }
    // 0x361910: a bolt 3..5 struck the frame before (its frames 0) flashes for 90 frames
    if s.flash.0 != 0 {
        s.flash.0 = 1;
        s.flash.1 += 1;
        if s.flash.1 >= 90 {
            s.flash.0 = 0;
        }
    } else if let Some(i) = (3..6).find(|&i| s.bolts[i].0 != 0 && s.bolts[i].1 == 0) {
        s.flash = (7, 0, BOLT_YAW[i], i as i16 - 3);
    }
    f.s38.flicker = f.rng_f();
    // 0x361B20
    let s = &mut f.s38;
    s.flip = if s.flip + 1 < 50 { s.flip + 1 } else { 0 };
    for i in 0..6 {
        if f.s38.bolts[i].0 != 0 {
            let b = &mut f.s38.bolts[i];
            b.1 += 1;
            if b.1 >= 90 {
                b.0 = 0;
            }
        } else if f.rand().is_multiple_of(120) {
            f.s38.bolts[i] = (1, 0);
        }
    }
    let s = &mut f.s38;
    if s.cycle == 0x6A && f.e4e1 != 4 {
        f.cam.shake(2);
    }
    s.spin = if s.spin + 0x28 < 0x2AAB { s.spin + 0x28 } else { 0 };
    s.cycle = if s.cycle + 1 < 0xB5 { s.cycle + 1 } else { 0 };
    s.beat = if s.beat + 1 < 0x3C { s.beat + 1 } else { 0 };
    // ([64D4F8] 0.0072)
    s.level += f32::from_bits(0x3BEB_EDFA);
    if 1.0 <= s.level {
        s.level = 0.0;
    }
    if s.smoke.0 != 0 {
        s.smoke.1 += 1;
        if s.smoke.1 >= 120 {
            s.smoke.0 = 0;
        }
    }
    // The draw routines consume these two rolls before the splash task.
    // The intro smoke replaces the ordinary wheel routine.
    f.rig.arm_y = (f.rng_f() - 0.5) * 0.01;
    f.rig.wheel_y = if f.s38.smoke.0 == 0 { (f.rng_f() - 0.5) * 0.015 } else { 0.0 };
    splashes(f, g, f32::from_bits(0x4039_999A));
    // 0x3609CC: the water drawn while [5F7B44] is 0; it counts down, 90 again when [64E4CE] changes
    let w = &mut f.water;
    w.shown = w.hide == 0;
    w.hide = w.hide.saturating_sub(1);
    if f.e4ce != w.was_e4ce {
        w.hide = 0x5A;
    }
    w.was_e4ce = f.e4ce;
}

/// The water's splashes on stages 5 / 24 / 38 (their [gp+0x630]: the water's height `level`). 0x30F580 (with [65081D]
/// the phase): a limb (0x5E1EB0's bones) of a side with +0x53 out of the water from a cell of attribute 5 / 6
/// (0x30AA08) spawns a splash (0x30E818: two floats unless the pool is full). Stage 5 also
/// splashes on entry. The particle spray isn't drawn. 0x30E950: a splash lasts 36 frames. Before
/// them the wading limbs' rings (0x30E1C8), between them the rings' frames (0x30DCF0); f.water keeps what is drawn.
fn splashes(f: &mut Fight, g: &Ground, level: f32) {
    if f.x081d == f.e4e1 && f.spray_pause == 0 {
        wading(f, g, level);
        for p in 0..2 {
            if f.sides[p].b53 == 0 {
                continue;
            }
            for b in [2, 1, 3, 9, 5, 11] {
                let [now, was] = f.sides[p].sk.joints_was[b];
                let leaving = level < now[1] && was[1] <= level && matches!(g.floor(f.e2e0, was[0], was[2]), 5 | 6);
                // 0x30F774 compares the 60-frame peak minus the surface plus
                // one to 1.2. Stage 5's peak starts at zero, above its sea.
                let entering = f.e2e0 == 5 && now[1] < level && level < was[1] && matches!(g.floor(f.e2e0, now[0], now[2]), 5 | 6);
                if entering {
                    // 0x30F828, 0x30F150: each spray droplet gets one
                    // size and two angles before the larger splash.
                    let drops = ((1.0 - level) * 0.125 * 32.0 + 32.0) as usize;
                    for _ in 0..drops {
                        f.rng_f();
                        f.rand();
                        f.rand();
                    }
                }
                if leaving || entering {
                    if let Some(i) = f.s38.splash.iter().position(|s| s.0 == 0) {
                        f.s38.splash[i] = (1, 0);
                        // 0x30E818: its place on the water ([64B99C] / [64B9A0]), its size's and alpha's scales, its ring's
                        // size [64B9D8]
                        let y = match f.e2e0 {
                            5 if entering => level + 0.00001,
                            5 => now[1],
                            24 => f32::from_bits(0x3F88_F5C3),
                            _ => f32::from_bits(0x4037_0A3D),
                        };
                        let scale = (f.rng_f() + 1.5) * if f.e2e0 == 5 { 1.125 } else { 2.25 };
                        let alpha = f.rng_f() * 0.25 + 0.75;
                        f.water.splash[i] = Splash { at: [now[0], y, now[2]], alpha, scale, ring: if entering { 0.5 } else { 0.3 } };
                        f.water.order.push(i as u8);
                    }
                }
            }
        }
    }
    rings(f);
    // (in the list's order: a free one takes the last one's place)
    for i in f.water.order.clone() {
        let s = &mut f.s38.splash[usize::from(i)];
        s.1 += 1;
        let frames = s.1;
        if frames == 0x10 {
            // ([gp+0x634] 1: a ring, [64B9A4] over it)
            let w = f.water.splash[usize::from(i)];
            ring(f, [w.at[0], w.at[1] + f32::from_bits(0x38D1_B717), w.at[2]], w.ring);
        }
        if frames >= 0x24 {
            f.s38.splash[usize::from(i)].0 = 0;
            if let Some(k) = f.water.order.iter().position(|&o| o == i) {
                f.water.order.swap_remove(k);
            }
        }
    }
}

/// The water's rings and splashes as stages 24 / 38 draw them (kept last in Fight: no fixture has them): the rings
/// 0x5E24C0 (24 of 0x20: +0 the place, +0x10 its frames, +0x18 its size) in their list's order (+0x300; a free one
/// takes the last one's place), the wading limbs' waits 0x66E560 (per side, bones 3 and 9), the splashes' places and
/// sizes (0x5E2830 by its record: +0, +0x1C the alpha's scale, +0x20 the size's, +0x24 its ring's size) in their
/// list's order (+0x180); and stage 38's [5F7B44] (90 frames hidden after [64E4CE] changes, [5F7B48] the one seen),
/// `shown` as the draws saw it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    pub rings: Vec<Ring>,
    pub wait: [[i32; 2]; 2],
    pub splash: [Splash; 8],
    /// Stage 5's blast timer and the 180 droplets at 0x67BE90.
    pub blast: u8,
    pub drops: Vec<u8>,
    pub order: Vec<u8>,
    pub hide: u16,
    pub was_e4ce: u8,
    pub shown: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ring {
    pub rec: u8,
    pub at: [f32; 3],
    pub frames: i16,
    pub size: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Splash {
    pub at: [f32; 3],
    pub alpha: f32,
    pub scale: f32,
    pub ring: f32,
}

/// 0x30DC00 (0x30DAF0 the first free record): a ring at `at` (its height the stage's: 24 [64B988], 38 [64B98C]) of
/// size `size`; none with all 24 in use ([gp+0x638] lets all through on these stages).
fn ring(f: &mut Fight, at: [f32; 3], size: f32) {
    let Some(rec) = (0..24u8).find(|r| !f.water.rings.iter().any(|g| g.rec == *r)) else { return };
    let y = if f.e2e0 == 24 { f32::from_bits(0x3F88_F5C3) } else { f32::from_bits(0x4036_6666) };
    f.water.rings.push(Ring { rec, at: [at[0], y, at[2]], frames: 0, size });
}

/// 0x30DCF0: each ring a frame older, free (0x30DB58) once its frames / 2 reach 19.
fn rings(f: &mut Fight) {
    for rec in f.water.rings.iter().map(|r| r.rec).collect::<Vec<_>>() {
        let w = &mut f.water.rings;
        let Some(i) = w.iter().position(|r| r.rec == rec) else { continue };
        w[i].frames = w[i].frames.wrapping_add(1);
        if (w[i].frames >> 1) as u16 >= 0x13 {
            w.swap_remove(i);
        }
    }
}

/// 0x30E1C8: a side with +0x53's bones 3 and 9 under the water over a cell of attribute 5 / 6 (0x30AA28 where it is
/// now), moved more than [64B994] 0.005 since the frame before (0x28D760), make a ring of 0.75 ([64B998] over the
/// water) and wait 15 frames.
fn wading(f: &mut Fight, g: &Ground, level: f32) {
    for p in 0..2 {
        if f.sides[p].b53 == 0 {
            continue;
        }
        for (j, b) in [3, 9].into_iter().enumerate() {
            let [now, was] = f.sides[p].sk.joints_was[b];
            let wait = f.water.wait[p][j];
            if now[1] < level && wait <= 0 && matches!(g.floor(f.e2e0, now[0], now[2]), 5 | 6) {
                let v: [f32; 3] = std::array::from_fn(|k| now[k] - was[k]);
                let d = madd(madd(v[0] * v[0], v[1], v[1]), v[2], v[2]).abs().sqrt();
                if f32::from_bits(0x3BA3_D70A) < d {
                    ring(f, [now[0], level + f32::from_bits(0x38D1_B717), now[2]], 0.75);
                    f.water.wait[p][j] = 15;
                }
            } else if wait > 0 {
                f.water.wait[p][j] = wait - 1;
            }
        }
    }
}

/// The bolts' yaws (0x5F7A60 + 0x20 i + 0x18, 0x371B38 of 0x5F7970's places at the stage's load 0x3604F0).
const BOLT_YAW: [u32; 6] = [0x3AA0, 0x57E7, 0x7407, 0x605D, 0x4A3F, 0x2707];

/// 0x325578 (stage 9's task).
fn nine(f: &mut Fight) {
    // the intro's second side's turn ([64E308] changed twice, now 1 or 2) starts [6530E8] at [653102]. shortcut: its
    // [6530F8] is not ported
    if f.e308 != f.x3100[0] {
        f.x3100[1] = f.x3100[1].wrapping_add(1);
    }
    if matches!(f.e308, 1 | 2) && f.x3100[1] == 2 {
        f.x30e8 = (f.x3102 as i16).into();
    }
    f.x3100[0] = f.e308;
    if f.e4e1 != 3 && f.e452 == 0 {
        let v = f.x3102.wrapping_add(1);
        f.x3102 = if (v as i16) < 0x77F { v } else { 0x707 };
        if f.e4df == 1 && f.mode != 7 {
            f.x30e8 += 1;
            if f.x30e8 >= 0x77F {
                f.x30e8 = 0x707;
            }
        }
    }
    // 0x328504 (with [653848] 1, always so far): the clock into the replay's record (+0x30)
    if f.e4e1 < 3 {
        let clock = f.x30e8 as u16;
        if let Some(r) = f.replay.newest_mut(f.e4e1, f.e2e2) {
            r.stage = clock;
        }
    }
    // 0x329F20 (every frame): at 0x707 the stage's moving object takes a random one of 8 places (drawn, not fought with)
    if f.x30e8 == 0x707 {
        f.rand();
    }
    lamps(f);
    // 0x3282C4 (after): the replay's clock from the record played. shortcut: its objects (+0x34..) are not ported
    if f.e4e1 == 3 {
        if let Some(r) = f.replay.played() {
            f.x30e8 = r.stage.into();
        }
    }
    // 0x32A2B8 / 0x32A3A0 (last: a replay's shakes by the clock just played)
    if f.e452 == 0 {
        match f.x30e8 {
            0x243 => f.cam.shake(4),
            0x3BF | 0x3FB | 0x5DB | 0x617 => f.cam.shake(3),
            _ => {}
        }
        if f.ef60 == 0 && f.e4df != 0 && f.e4e1 != 3 && f.mode != 7 && matches!(f.x3102, 0x1BE | 0x1D7 | 0x1F0 | 0x20E | 0x617) {
            f.cam.shake(1);
        }
    }
}

/// 0x328500 / 0x328908 (stage 9's task): a fighter against a danger wall (+0x40 4 or +0x63 2; the first side's
/// first) hits the lamp nearest it (the walls' rows of five at height 1.7, 2 apart, 10 out; the middle one's row first,
/// within 10000): 1, then 2 frames on (2, not with [64E452]) its sparks fly (3 for 0x5A frames, then 4 out), drawing
/// 1793 of the game's random numbers (0x329038 160 x 7, 0x329570 25 x 7, 0x3299F8 7 x 4 by 0x2B4618; 0x328F20 160 x
/// 2, 0x329568 25 x 6 by 0x2B45F0); a hit lamp flashes 0x46 frames ([6530F2], counted down but in replays and
/// pauses). All lit again in a replay's first frame after the flash, and when the fight's phase turns to 0.
/// shortcut: the sparks themselves, the flash's colour and the replay's lamps are not ported
fn lamps(f: &mut Fight) {
    if (f.e4e1 == 4 && f.x081d != 4 && f.lamp_flash == 0) || (f.e4e1 == 0 && f.x081d != 0) {
        f.lamps.iter_mut().for_each(|l| l.0 = 0);
        if f.e4e1 == 0 {
            f.lamp_flash = 0;
        }
    }
    let at = |i: usize| {
        let (w, k) = ((i / 5) as i32, (i % 5) as i32);
        let a = (2 - k) as f32 * 2.0;
        match w {
            0 => [-a, 1.7, -10.0],
            1 => [-10.0, 1.7, a],
            2 => [a, 1.7, 10.0],
            _ => [10.0, 1.7, -a],
        }
    };
    // 0x3282C4: a replay's first frame puts the lamps out, then its records hit them again (not stepping back)
    if f.e4e1 == 3 {
        if f.x081d != 3 {
            f.lamps.iter_mut().for_each(|l| l.0 = 0);
        }
        if let Some(r) = f.replay.played() {
            f.lamp_flash = r.flash;
        }
        if let Some([k, by]) = f.replay.played().map(|r| r.lamp) {
            if let (true, true, Some(l)) = (f.replay.f3fe == 0, by != 0, f.lamps.get_mut(usize::from(k))) {
                l.0 = 1;
            }
        }
        // (stepped back [64F3FE] or jumped to the oldest [64F3FF]: all out)
        if f.replay.f3fe != 0 || f.replay.f3ff != 0 {
            f.lamps.iter_mut().for_each(|l| l.0 = 0);
        }
    }
    let side = if f.e4e1 == 3 { None } else { f.sides.iter().position(|s| s.b40 == 4 || s.b63 == 2) };
    if f.e4e1 < 3 {
        let flash = f.lamp_flash;
        if let Some(r) = f.replay.newest_mut(f.e4e1, f.e2e2) {
            (r.flash, r.lamp[1]) = (flash, side.map_or(0, |p| p as u8 + 1));
        }
    }
    if let Some(p) = side.map(|p| f.sides[p].pos) {
        let d = |i: usize| {
            let q = at(i);
            let (dx, dy, dz) = (p[0] - q[0], p[1] - q[1], p[2] - q[2]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        let (mut best, mut row) = (f32::from_bits(0x461C_4000), 0);
        for w in 0..4 {
            if d(5 * w + 2) < best {
                (best, row) = (d(5 * w + 2), w);
            }
        }
        let mut k = 2;
        for j in [0, 1, 3, 4] {
            if d(5 * row + j) < best {
                (best, k) = (d(5 * row + j), j);
            }
        }
        f.lamps[5 * row + k].0 = 1;
        // 0x25E0B0: the lamp's blast during a KO suppresses the replay.
        if f.e4e1 == 2 && f.e4df == 1 && f.ef60 == 0 && !matches!(f.e2e2, 9 | 0xB | 0xD | 0xF | 0x12) {
            f.skip_replay = true;
        }
        if f.e4e1 < 3 {
            if let Some(r) = f.replay.newest_mut(f.e4e1, f.e2e2) {
                r.lamp[0] = (5 * row + k) as u8;
            }
        }
    }
    for i in 0..20 {
        let (s, t) = f.lamps[i];
        f.lamps[i] = match s {
            1 => {
                f.lamp_flash = 0x46;
                (2, 2)
            }
            2 if f.e452 != 0 => (s, t),
            2 if t > 1 => (2, t - 1),
            2 => {
                for _ in 0..(160 + 25) * 7 + 7 * 4 + 160 * 2 + 25 * 6 {
                    f.rand();
                }
                (3, 0x5A)
            }
            3 if f.e452 != 0 => (s, t),
            3 => (if t == 1 { 4 } else { 3 }, t - 1),
            _ => (s, t),
        };
    }
    if f.e4e1 != 3 && f.e452 == 0 && f.lamp_flash != 0 {
        f.lamp_flash -= 1;
    }
}

/// The stages' sway 0x5E1890 (0x30C008 sets it up from 0x63BFE0's entry, 0x30C260 steps it): +0 its kind (1, or 0
/// with a wait +0x38 up to +0x3E = +0x3A + rand % +0x3C), +1 / +2 the two waves' shapes (0x30C550); the u16s +4 / +6
/// (the first wave's period's base and range, +8 the period, +0xA its frame), +0xC / +0xE (the second's period and
/// frame); the f32s +0x10 (the level), +0x14 / +0x18 (the first wave's height's base and range, +0x1C the height) and
/// +0x20 (the second's height); the u16s +0x28 / +0x2A (the wind's pitch and yaw), +0x2C / +0x2E / +0x30 and +0x32 /
/// +0x34 / +0x36 (their swing's size, frame and period); the wind's ring 0x5E18D0 of 32 vectors (0x10 apart) and
/// [65082C] the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sway {
    pub kind: u8,
    pub wave: [u8; 2],
    /// +4 / +6 / +8 / +0xA / +0xC / +0xE
    pub h: [i16; 6],
    /// +0x10 / +0x14 / +0x18 / +0x1C / +0x20
    pub level: [f32; 5],
    /// +0x28 .. +0x36
    pub turn: [i16; 8],
    /// +0x38 / +0x3A / +0x3C / +0x3E
    pub wait: [i16; 4],
    pub ring: [[f32; 3]; 32],
    pub at: u32,
}

/// 0x63BFE0's entries (stage: 0x5E16E0 for 0 (with [64EF60] but not [64EF62]: 0x5E16B0's zeros), 0x5E1770 for 2 / 9,
/// 0x5E1800 for 5, 0x5E17A0 for 10 / 11, 0x5E1710 for 15, 0x5E1740 for 21, 0x5E1860 for 31, 0x5E1830 for 41): +0 the
/// level, +4 / +0x16 the shapes, +8 / +0x10 the height's base and range, +0xC / +0x14 the period's base and range, +0x18
/// the second height, +0x1C its period, +0x1E .. +0x2C (to +0x28 / +0x2A / +0x2C / +0x30 / +0x32 / +0x36 / +0x3A and
/// +0x3E / +0x3C).
type SwayEntry = (f32, [u8; 2], [f32; 2], [i16; 2], f32, i16, [i16; 8]);
const SWAYS: [(&[u8], SwayEntry); 8] = [
    (&[0], (0.0, [1, 4], [0.03, 0.01], [15, 5], 0.02, 3, [0, -16384, 0, 0, 0, 0, 0, 0])),
    (&[15], (0.0, [1, 0], [0.02, 0.01], [30, 100], 0.0, 0, [0, 5461, 0, 0, 0, 0, 0, 0])),
    (&[21], (0.01, [1, 1], [0.0, 0.005], [0, 10], 0.01, 180, [0, 0, 10922, 17, 0, 0, 0, 0])),
    (&[2, 9], (-0.03, [6, 1], [0.05, 0.02], [200, 100], 0.01, 10, [16384, 0, 16384, 8, -32768, 10, 0, 0])),
    (&[10, 11], (0.005, [1, 1], [0.005, 0.005], [200, 60], 0.005, 20, [-32768, 0, 9102, 50, 7281, 120, 0, 0])),
    (&[5], (0.01, [1, 1], [0.01, 0.01], [100, 0], 0.01, 20, [0, 8192, 14563, 15, 3640, 12, 0, 0])),
    (&[41], (-0.003, [1, 1], [0.01, 0.005], [240, 100], 0.005, 210, [0, 16384, 7281, 140, 0, 0, 0, 0])),
    (&[31], (-0.01, [1, 2], [0.01, 0.04], [150, 30], 0.01, 20, [0, 8192, 0, 0, 0, 0, 0, 0])),
];

/// 0x30C008 (the stage's load): the stage's entry into 0x5E1890 (kind 1), the periods' first random lengths and the
/// first wave's height; the ring cleared. shortcut: [650838] (stages 2 / 9: the wind only inside 0x3176E8's boxes) is
/// not kept; with wind() it would be
pub fn sway_set_up(f: &mut Fight) {
    let e = SWAYS.iter().find(|e| e.0.contains(&f.e2e0) && !(f.e2e0 == 0 && f.ef60 != 0 && f.ef62 == 0)).map_or(Default::default(), |e| e.1);
    let (level, wave, height, period, second, second_period, t) = e;
    let mut w = Sway { kind: 1, wave, level: [level, height[0], height[1], 0.0, second], ..Default::default() };
    w.h = [period[0], period[1], period[0], 0, second_period, 0];
    w.turn = [t[0], t[1], t[2], 0, t[3], t[4], 0, t[5]];
    w.wait = [0, t[6], t[7], t[6]];
    if w.h[1] != 0 {
        w.h[2] = w.h[2].wrapping_add((i32::from(f.rand()) % i32::from(w.h[1])) as i16);
    }
    w.level[3] = w.level[1] + w.level[2] * f.rng_f();
    if w.wait[2] != 0 {
        w.wait[3] = w.wait[3].wrapping_add((i32::from(f.rand()) % i32::from(w.wait[2])) as i16);
    }
    f.sway = w;
}

/// 0x30C550: a wave of shape `kind` and height `h` at `frame` of `period`: 0 none, 1 (1 + cos) / 2 from the trough, 2
/// a triangle, 3 |sin|, 4 1 - |cos|, 5 the second half of 1's, 6 on for the first half; 7 and up flat.
fn wave(kind: u8, h: f32, frame: i16, period: i16) -> f32 {
    if period == 0 {
        return 0.0;
    }
    let (frame, period) = (i32::from(frame), i32::from(period));
    let step = |p: i32| 0x10000 / p * frame;
    match kind {
        0 => 0.0,
        1 => h * ((cos16(step(period) + 0x8000) + 1.0) * 0.5),
        5 => {
            let a = (step(period) - 0x8000) & 0xFFFF;
            if 0x7FFF < a {
                h * ((cos16(a) + 1.0) * 0.5)
            } else {
                0.0
            }
        }
        2 => {
            let half = period / 2;
            if half == 0 {
                return h;
            }
            let k = if frame < half { frame } else { i32::from((period - (frame + 1)) as i16) };
            h * (k as f32 / half as f32)
        }
        3 => {
            let v = sin16(step(period));
            if 0.0 < v {
                h * v
            } else {
                h * -v
            }
        }
        4 => {
            let v = cos16(step(period));
            if 0.0 < v {
                h * (1.0 - v)
            } else {
                v * h + h
            }
        }
        6 => {
            if period / 2 < frame {
                0.0
            } else {
                h
            }
        }
        _ => h,
    }
}

/// 0x30C788: a swing of `size` at `frame` of `period`, a triangle from -size / 2 to size / 2 (0 for negatives:
/// 0x3A4B78, an unsigned cut).
fn swing(size: f32, frame: i16, period: i16) -> i32 {
    let (frame, period) = (i32::from(frame), i32::from(period));
    let half = period / 2;
    if half == 0 {
        return 0;
    }
    let k = if frame < half { frame } else { period - (frame + 1) };
    (size * (k as f32 / half as f32 - 0.5)) as u32 as i32
}

/// The frame counter h[i] to its period h[period] (+1, 0 again at the period).
fn tick(h: &mut [i16], i: usize, period: usize) -> bool {
    h[i] = h[i].wrapping_add(1);
    if h[i] < h[period] {
        return false;
    }
    h[i] = 0;
    true
}

/// 0x30C260 (after the stage's task at 0x308E8C, not when [64E452] is 1): kind 0 waits (a new random wait at its end)
/// and blows nothing; kind 1 blows the two waves' sum over the level (not below 0) toward the swung pitch and yaw,
/// a new random period and height at the first wave's end. Each frame takes the ring's next vector. shortcut: the
/// blasts 0x30C900 ([64E334] from stages 8, 10 and 20's tasks, 30 frames, [650830] / [650834]) are not ported
pub fn sway(f: &mut Fight) {
    if f.e452 == 1 {
        return;
    }
    let mut w = f.sway;
    let blow = match w.kind {
        0 => {
            if tick(&mut w.wait, 0, 3) {
                w.wait[3] = w.wait[1];
                if w.wait[2] != 0 {
                    w.wait[3] = w.wait[3].wrapping_add((i32::from(f.rand()) % i32::from(w.wait[2])) as i16);
                }
            }
            [0.0; 3]
        }
        1 => {
            let v = w.level[0] + wave(w.wave[0], w.level[3], w.h[3], w.h[2]) + wave(w.wave[1], w.level[4], w.h[5], w.h[4]);
            let v = if v < 0.0 { 0.0 } else { v };
            if tick(&mut w.h, 3, 2) {
                w.h[2] = w.h[0];
                if w.h[1] != 0 {
                    w.h[2] = w.h[2].wrapping_add((i32::from(f.rand()) % i32::from(w.h[1])) as i16);
                }
                w.level[3] = w.level[1] + w.level[2] * f.rng_f();
            }
            tick(&mut w.h, 5, 4);
            let t = |i: usize| w.turn[i] as u16 as i32;
            let pitch = t(0) + swing(t(2) as f32, w.turn[3], w.turn[4]);
            let yaw = t(1) + swing(t(5) as f32, w.turn[6], w.turn[7]);
            tick(&mut w.turn, 3, 4);
            tick(&mut w.turn, 6, 7);
            let c = cos16(pitch);
            [v * sin16(yaw) * c, v * sin16(pitch), v * cos16(yaw) * c]
        }
        _ => {
            f.sway = w;
            return;
        }
    };
    w.ring[(w.at & 0x1F) as usize] = blow;
    w.at = (w.at + 1) & 0x1F;
    f.sway = w;
}

/// 0x30C800: the wind `delay` frames ago (none in a K.O.'s win pose [64E4E1] 4 with [64E336] 1, or in replays with
/// [64E35B] 0x49 / 0x3F). shortcut: no blasts (sway) nor boxes (sway_set_up)
pub fn wind(f: &Fight, delay: u32) -> [f32; 3] {
    if (f.e4e1 == 4 && f.e336 == 1) || (f.ef60 != 0 && matches!(f.e35b, 0x49 | 0x3F)) {
        return [0.0; 3];
    }
    f.sway.ring[(f.sway.at.wrapping_sub(delay).wrapping_sub(1) & 0x1F) as usize]
}

/// 0x218790: the fighters' records.
fn records(f: &mut Fight, c: &Common) {
    for p in 0..2 {
        let (s, l) = (f.sides[p], f.cam.last[p]);
        let r = &mut f.cam.rec[p];
        r.b10 = u8::from(matches!(s.state, 7..=9 | 0xF));
        r.b11 = u8::from(r.b10 != l.b18 || s.action != l.h12);
        r.b14 = u8::from(r.b10 == 1 && s.action.wrapping_sub(0x237) < 4);
        r.b15 = u8::from(s.fba0 == 2 || s.fba0 == 4);
        if r.b11 != 0 {
            if r.b12 != 0 {
                if !(matches!(s.action, 0xC3..=0xC5) && r.b10 == 0) {
                    r.b12 = 0;
                }
            } else if matches!(s.action, 0xC4 | 0xC5) && r.b10 == 0 {
                (r.b12, r.pos) = (1, s.pos);
            }
        }
    }
    let d = &c.camera;
    for p in 0..2 {
        let s = f.sides[p];
        if f.cam.rec[p].b11 == 0 {
            continue;
        }
        let was = f.cam.rec[p].b13;
        f.cam.rec[p].b13 = 0;
        if s.b32 != 0 {
            continue;
        }
        // 0x443578: {s8 character, s8 +0x10, s16 action} up to a negative character
        for a in (0x443578..).step_by(4).take(256) {
            let ch = d.u8(a) as i8;
            if ch < 0 {
                break;
            }
            let r = f.cam.rec[p];
            if i32::from(ch) == i32::from(s.chr) && d.u8(a + 1) as i8 == r.b10 as i8 && i32::from(d.u16(a + 2) as i16) == i32::from(s.action) {
                f.cam.rec[p].b13 = 1;
                if was == 0 {
                    f.cam.x2a80 = f.e460.into();
                }
                break;
            }
        }
    }
    if f.e4e1 == 3 {
        // 0x2189CC: the replay's record played: unless its camera kind +6 is 0x80, both +0x13 from +9, +0x2A80 from
        // +0xA, the +0x15s from +0xC / +0xD, the +0x11s cleared. shortcut: the kind 0x80 (the view kept) is not ported
        let Some(h) = f.replay.played().map(|r| r.head) else { return };
        if h[6] & 0xF0 != 0x80 {
            (f.cam.rec[0].b13, f.cam.rec[1].b13) = (h[9], h[9]);
            f.cam.x2a80 = i16::from_le_bytes([h[0xA], h[0xB]]) as u32;
            (f.cam.rec[0].b15, f.cam.rec[1].b15, f.cam.rec[0].b11, f.cam.rec[1].b11) = (h[0xC], h[0xD], 0, 0);
        }
        return;
    }
    if f.cam.rec[0].b13 == 0 && f.cam.rec[1].b13 == 0 {
        f.cam.x2a80 = f.e460.into();
    }
}

/// 0x21DE70: the camera's mode (the one asked when pending).
fn mode_of(k: &Camera) -> u8 {
    if k.x409 != 0 {
        k.x408
    } else {
        k.x7cb
    }
}

/// 0x218A68: the fight's checks. shortcut: the changes of the round's phase ([64E4E1], [64E308], [64E312], [64E4F1],
/// the stage, [64E54D] 9.. / 0xE.. / 0x11.., mode 6 / 8 / 9 / 0x10, [64EF60]) are not ported: only the steady fight.
fn phase(f: &mut Fight, c: &Common, g: &Ground) {
    if f.cam.x7d0 == 0 || mode_of(&f.cam) == 0 {
        return;
    }
    if f.cam.x7d5 != f.e4e1 && f.e4e1 == 0 {
        round_start(f, g);
    }
    if f.cam.x7d6 != f.e308 {
        intro_view(f, c);
    }
    if f.cam.x7d1 != 0 && f.e4df != 0 {
        triggers(f, c, g);
    }
    if f.e4e1 == 1 && f.cam.x7cb == 1 {
        f.cam.x7df = 0;
    }
    // 0x218E54 tests the active camera as well as the pending one.
    // A fall keeps the fight view for one frame. Throws can cut to replay.
    if f.e4e1 == 3 && !matches!(mode_of(&f.cam), 6 | 8 | 9) && f.cam.x7cb != 6 {
        f.cam.request(8, None);
    }
    // 0x2193F4: start a fall, or return to the fight view after landing.
    if f.cam.x7d2 != 0 && f.e4df != 0 && f.cam.x7d8 != f.e312 {
        if f.e312 != 0 {
            f.cam.request(6, None);
        } else if f.ef60 == 0 || f.e2e0 != 21 || f.e32d == 0 {
            f.cam.request(1, None);
        }
    }
    // 0x219518: leaving the phases 2 / 4 stops the shake
    if f.cam.x7d5 != f.e4e1 && matches!(f.cam.x7d5, 2 | 4) {
        f.cam.shake(0);
    }
}

/// 0x218C18 (a round's start, [64E4E1] newly 0): with [64E309] (or [64E4DF] 2, [64E54D] 0xB / 7) the camera set up
/// again (0x21C558), mode 1 at once (+0x7C8 1, 0x21DD90), a cut (+0x7CF), and the sides +0x7DB / +0x7DC 1 when the
/// eye's place on the first side across the fighters (0x22AAF8) has a wall within 1 and nearer than the other's.
/// shortcut: without them (mode 4, the round's opening view, its request by the way to the fighters) is not ported.
fn round_start(f: &mut Fight, g: &Ground) {
    if f.e309 == 0 && f.e4df != 2 && !matches!(f.mode, 0xB | 7) {
        // 0x218D78: the round's opening view, mode 4 (flags 0x68: +0x790 [64E3D0], +0x798 1 when the view's yaw is
        // past the fighters' way's back half, +0x79A 1), or with +0x7DF mode 1 at once on that side
        let k = &mut f.cam;
        k.x3ec = 0;
        let back = u32::from((k.cur.yaw.wrapping_add(0x4000).wrapping_sub(i32::from(f.e460)) & 0xFFFF) > 0x8000);
        let req = [1 << 16, 0x68, u32::from(f.e3d0), back, 1, 0];
        if k.x7df != 0 {
            (k.x7cf, k.x7db) = (0, back as u8);
            k.request(1, Some(req));
            k.x7df = 0;
        } else {
            k.request(4, Some(req));
        }
        return;
    }
    let k = &mut f.cam;
    *k = Camera {
        rec: k.rec,
        last: k.last,
        x2a60: k.x2a60,
        x2a70: k.x2a70,
        x2a74: k.x2a74,
        x2a80: k.x2a80,
        x2a84: k.x2a84,
        x2a86: k.x2a86,
        x2a88: k.x2a88,
        e470: k.e470,
        e480: k.e480,
        e490: k.e490,
        e468: k.e468,
        e46c: k.e46c,
        e4a0: k.e4a0,
        e464: k.e464,
        e465: k.e465,
        ..Camera::default()
    };
    f.fall_yaw = 0;
    k.set_up(f.e4e0, f.e2e0);
    k.request(1, None);
    k.x7cf = 1;
    let (one, two) = across(g, f.sides[0].pos, f.sides[1].pos);
    let (one, two) = (near(g, one[0], one[1]), near(g, two[0], two[1]));
    let side = one.dist < 1.0 && wall(two.kind) && one.dist < two.dist;
    (k.x7db, k.x7dc) = (u8::from(side), u8::from(side));
}

/// 0x22AAF8: the two places (x, z) 0x2217E0's distance (3.5 at least) across the fighters' middle, the first side's
/// first.
fn across(g: &Ground, a: [f32; 3], b: [f32; 3]) -> ([f32; 2], [f32; 2]) {
    let mid = [(a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5];
    let way = (i32::from(atan2(-(b[2] - a[2]), b[0] - a[0])) - 0x4000) & 0xFFFF;
    let r = distance(g, [a, b], 0, 3.5, f32::from_bits(0x3F1E_9D93));
    let (dx, dz) = (r * cos16(way), 0.0 - r * sin16(way));
    ([mid[0] + dx, mid[1] + dz], [mid[0] - dx, mid[1] - dz])
}

/// 0x21EA78: the way fighter `p` flies when hit (states 7..9 / 0xF; else 0): for an action listed at 0x43B9A0 (0x30-byte
/// records) the way to its point +0x10 (at the fighter on the floor 0x305668, turned +0x14 + 0x4000, mirrored by
/// +0x3A), else +0x14 for the reactions 1 / 4 / 6 / 9 / 0xB (0x2C2648), the way back from it for the others.
fn fly_way(f: &Fight, c: &Common, g: &Ground, p: usize) -> u32 {
    let s = &f.sides[p];
    if !matches!(s.state, 7..=9 | 0xF) {
        return 0;
    }
    let d = &c.camera;
    let listed = (0x43_B9A0u32..).step_by(0x30).take(4096).map(|a| (a, d.u32(a))).take_while(|&(_, v)| v != 0xFFFF).find(|&(_, v)| v == u32::from(s.action));
    if let Some((r, _)) = listed {
        let mut m = Mat::IDENTITY;
        m.translate([s.pos[0], g.height(s.pos[0], s.pos[2]), s.pos[2]]);
        m.rot_y((s.b14.wrapping_add(0x4000) & 0xFFFF) as i32);
        if s.b3a != 0 {
            m.scale([-1.0, 1.0, 1.0]);
        }
        let q = m.point([d.f32(r + 0x10), d.f32(r + 0x14), d.f32(r + 0x18)]);
        return u32::from(atan2(s.pos[2] - q[2], q[0] - s.pos[0]));
    }
    if matches!(s.b45, 1 | 4 | 6 | 9 | 0xB) {
        s.b14
    } else {
        s.b14.wrapping_add(0x8000)
    }
}

/// 0x22AC58: whether the camera's side `side` (+0x7DB) flips for fighter `p` flown 5 its way (0x21EA78; out of a wall
/// 0x305E90 along its normal): the eye's place on this side across the fighters (0x22AAF8) in a wall (0x307CD8, the
/// camera's wall kinds, behind its edge) and the other side's 1 off the walls and 1.5 farther.
fn flips(f: &Fight, c: &Common, g: &Ground, p: usize, side: u8) -> bool {
    let mut pos = [f.sides[0].pos, f.sides[1].pos];
    let yaw = fly_way(f, c, g, p) as i32;
    let q = &mut pos[p];
    (q[0], q[2]) = (q[0] + cos16(yaw) * 5.0, q[2] - sin16(yaw) * 5.0);
    let w = g.wall(q[0], q[2]);
    if w.kind >= 8 {
        let a = w.angle.wrapping_add(0x4000) as i32;
        (q[0], q[2]) = (q[0] + w.dist * cos16(a), q[2] - w.dist * sin16(a));
    }
    let (one, two) = across(g, pos[0], pos[1]);
    let (here, there) = if side == 0 { (one, two) } else { (two, one) };
    let a = near(g, here[0], here[1]);
    if !wall(a.kind) {
        return false;
    }
    let b = near(g, there[0], there[1]).dist;
    a.dist < 0.0 && 1.5 < b - a.dist && 1.0 < b
}

/// 0x219548 (the intro's side [64E308] changed): side 1 / 2's turn shows a program (mode 3 at that fighter, flags 3)
/// by its character and action (0x21D8B0) or 0x15B (0x15A with [64E4D6]; the story's 0x15C / 0x15D); the intro's
/// end ([64E308] 0) mode 1 at once with [64E309] or in the story modes, else the opening view (mode 4, flags 0x68).
fn intro_view(f: &mut Fight, c: &Common) {
    let story = matches!(f.mode, 9 | 0xB | 0xD | 0xF | 0x12);
    let k = &mut f.cam;
    k.x3ec = 0;
    match f.e308 {
        0 if f.e309 != 0 || story => {
            (k.x7db, k.x7dc, k.x7cf) = (0, 0, 1);
            k.request(1, None);
        }
        0 => k.request(4, Some([1 << 16, 0x68, u32::from(f.e3d0), 0, 0, 0])),
        1 | 2 => {
            let p = usize::from(f.e308 - 1);
            let s = &f.sides[p];
            let prog = match intro_program(&c.camera, story, s.chr, s.action) {
                0 => match (story, p) {
                    (true, 0) => 0x15D,
                    (true, _) => 0x15C,
                    _ if f.e4d6 != 0 => 0x15A,
                    _ => 0x15B,
                },
                r if story => c.camera.u32(r + if p == 0 { 8 } else { 4 }),
                r => c.camera.u32(r + if f.e4d6 == 0 { 8 } else { 4 }),
            };
            f.cam.request(3, Some([1 << 16, 3, p as u32, prog, 0, 0]));
        }
        _ => {}
    }
}

/// 0x21D8B0: the intro's program record (0x443618: 16 bytes {s16 character, s16 action, u32 program, u32 program
/// with [64E4D6] 0, u32 flags}, to a negative character) of a character's action: flags 1 outside the story modes,
/// 2 in them (not for action 0xA6); 0 none.
fn intro_program(d: &Data, story: bool, chr: u8, action: u16) -> u32 {
    for r in (0x443618..).step_by(0x10).take(1024) {
        let ch = d.u16(r) as i16;
        if ch < 0 {
            break;
        }
        let fl = d.u32(r + 0xC);
        if i32::from(ch) == i32::from(chr) && d.u16(r + 2) as i16 as i32 == i32::from(action as i16) && fl & if story { 2 } else { 1 } != 0 {
            return if story && action == 0xA6 { 0 } else { r };
        }
    }
    0
}

/// 0x223D80 (mode 8, the replay's): the target between the fighters ([64ACE4] the field of view), its height
/// 0.925 over the ground (raised 0.8 of the way the fighters' bone 2 tops pass the ground + 1.8); the eye goes
/// round it: +0x70's yaw +0x94 turns by its pitch +0x90 each frame at the distance 0x2217E0 x 1.15, 0.4 over the
/// ground (eye's or target's, the higher), +0x9C eased to 0.9 of the height over the ground (x 0.75 + the fighters'
/// distance, 4..12). At the start, or with a wall nearer than 1 behind the eye or a fighter's bone 0 nearer than 1.5,
/// the yaw goes where the walls are farthest (12 ways, 0x1555 apart; 0x307CD8) and the turn slows to 3/4; at the
/// start the turn is 0x6D either way (a random number) and the eye's easing slow (0x21D558, 24 / 4 / 16).
/// shortcut: +0x850 10 (the yaw kept from +0x24) is not ported.
fn replay_mode(f: &mut Fight, g: &Ground) {
    let p = [f.sides[0].pos, f.sides[1].pos];
    let tops = [f.sides[0].sk.joints[2][1], f.sides[1].sk.joints[2][1]];
    let k = &mut f.cam;
    let w = &mut k.want;
    w.target[0] = (p[0][0] + p[1][0]) * 0.5;
    (w.roll, w.fov) = (0.0, f32::from_bits(0x3F1E_9D93));
    w.target[2] = (p[0][2] + p[1][2]) * 0.5;
    let ground = g.height(w.target[0], w.target[2]);
    let top = if tops[1] < tops[0] { tops[0] } else { tops[1] };
    let over = ground + 1.8;
    let up = if over < top { top - over } else { 0.0 };
    w.target[1] = ground + 0.925 + up * 0.8;
    let height = |w: &View, e45c: f32| {
        let h = (w.target[1] - g.height(w.target[0], w.target[2])) * 0.75 + e45c;
        let h = if 12.0 < h { 12.0 } else { h };
        if h < 4.0 {
            4.0
        } else {
            h
        }
    };
    // the yaw with the farthest wall behind the eye among the 12 ways (none: the last), at the distance x 1.15
    let farthest = |w: &View, e460: u16| {
        let (mut best, mut yaw, mut r) = (0.0, 0, 0.0);
        for s1 in (0..=0xFFFF).step_by(0x1555) {
            r = distance(g, p, s1 - i32::from(e460), 3.0, w.fov) * 1.15;
            let (x, z) = (w.target[0] + r * sin16(s1), w.target[2] + r * cos16(s1));
            let d = near(g, x, z).dist;
            if best < d {
                (best, yaw) = (d, s1);
            }
        }
        (yaw, best, r)
    };
    if k.x7cc != 0 {
        k.init();
        (k.x7b2, k.x7cf, k.x7d1, k.x7d2, k.x7ca, k.x7c9, k.x7ce, k.x7b0, k.x7b1, k.x7b3) = (1, 1, 1, 1, 1, 1, 1, 1, 0, 0);
        (k.x114, k.xe0, k.xe8, k.xe4, k.xf0, k.xf4, k.xf8, k.x10c, k.x110) = (16.0, 24.0, 24.0, 24.0, 4.0, 4.0, 4.0, 4.0, 16.0);
        (k.x108, k.x100, k.x104) = (0x10, 0x10, 0x10);
        let h = height(&k.want, f.e45c);
        let side = f.rand() & 1;
        let k = &mut f.cam;
        (k.keep.pitch, k.keep.yaw, k.keep.dist) = (if side != 0 { 0x6D } else { -0x6D }, 0, h * 0.9);
        // 0x224000: a way with no wall (0x307CD8 kind below 9) takes a random yaw; no way with more room than 2: 3 more
        // tries, the distance one farther each (0x224118)
        for _ in 0..4 {
            let mut best = 0.0;
            for s1 in (0..=0xFFFF).step_by(0x1555) {
                let w = &f.cam.want;
                let r = distance(g, p, s1 - i32::from(f.e460), 3.0, w.fov) * 1.15;
                let n = near(g, w.target[0] + r * sin16(s1), w.target[2] + r * cos16(s1));
                if best < n.dist {
                    (f.cam.keep.yaw, best) = (s1, n.dist);
                }
                if n.kind < 9 {
                    f.cam.keep.yaw = i32::from(f.rand());
                    best = 10000.0;
                    break;
                }
            }
            if 2.0 < best {
                break;
            }
            f.cam.keep.dist += 1.0;
        }
    } else {
        k.x7cf = 0;
    }
    let k = &mut f.cam;
    if k.x7d9 != f.e2e0 {
        k.x7cf = 1;
    }
    let h = height(&k.want, f.e45c);
    k.keep.dist = (k.keep.dist - h * 0.9) * 0.95 + h * 0.9;
    k.keep.yaw = k.keep.yaw.wrapping_add(k.keep.pitch);
    let w = &mut k.want;
    let r = distance(g, p, k.keep.yaw - i32::from(f.e460), 3.0, w.fov) * 1.15;
    w.eye[0] = w.target[0] + r * sin16(k.keep.yaw);
    w.eye[2] = w.target[2] + r * cos16(k.keep.yaw);
    let (under, at) = (g.height(w.target[0], w.target[2]), g.height(w.eye[0], w.eye[2]));
    w.eye[1] = if at < under { under } else { at } + 0.4;
    let wall = near(g, w.eye[0], w.eye[2]);
    let kind = if f.e4df != 3 { wall.kind } else { 0 };
    let fin = k.fin.eye;
    let mut nearest = 9999.0;
    for s in &f.sides {
        let j = s.sk.joints[0];
        let (dx, dy, dz) = (j[0] - fin[0], j[1] - fin[1], j[2] - fin[2]);
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if d < nearest {
            nearest = d;
        }
    }
    let walled = wall.dist < 1.0 && kind >= 9 && !matches!(kind, 0xA | 0xC | 0xE | 0x10 | 0x14 | 0x16);
    if walled || nearest < 1.5 {
        let (yaw, _, r) = farthest(&k.want, f.e460);
        k.keep.yaw = yaw;
        k.x7cf = 1;
        let w = &mut k.want;
        w.eye[0] = w.target[0] + r * sin16(yaw);
        w.eye[2] = w.target[2] + r * cos16(yaw);
        k.keep.pitch = (k.keep.pitch as f32 * 0.75) as i32;
    }
    if f.e4e1 == 5 || k.x7d5 == 5 || f.replay.f400 != 0 {
        k.x7cf = 1;
    }
}

/// 0x2199E0: a fighter's new action may start a camera program: its triggers (per character [0x43B7E8 + 4 chr], the
/// common 0x4347E0, [0x43B8E8 + 4 chr], 0x433760; 0x18-byte records {+0x10 of the record, action, f32 wall distance
/// (> 0: farther, < 0: nearer), the kind (3: mode 3), the program}) chosen by the counter +0x7C4.
fn triggers(f: &mut Fight, c: &Common, g: &Ground) {
    // shortcut: [64E54D] 5 (0x219A24) is not ported
    if f.e4e1 != 4 && f.cam.x7cb == 0xF {
        return;
    }
    let d = &c.camera;
    let dist = [0, 1].map(|p| {
        let w = near(g, f.sides[p].pos[0], f.sides[p].pos[2]);
        if !wall(w.kind) {
            10000.0
        } else if w.dist < 0.0 {
            0.0
        } else {
            w.dist
        }
    });
    let (mut found, mut n, mut who) = ([0u32; 8], 0, 0);
    'players: for p in 0..2 {
        let (s, r) = (f.sides[p], f.cam.rec[p]);
        if r.b11 == 0 || s.b32 != 0 {
            continue;
        }
        let chr = u32::from(s.chr);
        let lists = [d.u32(0x43B7E8 + 4 * chr), 0x4347E0, d.u32(0x43B8E8 + 4 * chr), 0x433760];
        for &l in lists.iter().take_while(|&&l| l != 0) {
            for a in (l..).step_by(0x18).take(4096) {
                let kind = d.u32(a) as i32;
                if kind >= 2 {
                    break;
                }
                if d.u32(a + 4) as i32 != i32::from(s.action) || kind != i32::from(r.b10) {
                    continue;
                }
                let (dw, lim) = (dist[p], d.f32(a + 8));
                let ok = !(0.0 <= dw) || ((!(0.0 < lim) || !(dw <= lim)) && (!(lim < 0.0) || !(0.0 - lim < dw)));
                if ok && stage_ok(f, c, a, s.chr) {
                    (found[n], n, who) = (a, n + 1, p);
                    if n >= 8 {
                        break;
                    }
                }
            }
            if n != 0 {
                break 'players;
            }
        }
    }
    if n != 0 {
        let a = found[usize::from(f.cam.x7c4) % n];
        f.cam.x7c4 = f.cam.x7c4.wrapping_add(1);
        match d.u32(a + 0xC) {
            0 | 1 => f.cam.request(1, None),
            2 => f.cam.request(2, None),
            3 => f.cam.request(3, Some([1 << 16, 3, who as u32, d.u32(a + 0x10), 0, 0])),
            // 0x219DF4: [64E3C8] set: 5/6 of the frames, rounded
            5 => {
                let n = d.u32(a + 0x14);
                let n = if f.e3c8 != 0 { (n.wrapping_mul(5).wrapping_add(3) as i32 / 6) as u32 } else { n };
                f.cam.request(5, Some([1 << 16, 0x21, who as u32, n, 0, 0]));
            }
            // 0x219E7C: the win pose's view (its record [x2a84]); in the story modes on [64E4E1] 4, or none found:
            // kind 0xC. shortcut: kind 0xC (mode 12) and kind 7 (0x219E5C) are not ported
            0xB => {
                let story = matches!(f.e2e2, 9 | 0xB | 0xD | 0xF | 0x12) && f.e4e1 == 4;
                if !story && (f.cam.x2a84 as i8) >= 0 {
                    f.cam.request(0xB, Some([1 << 16, 3, who as u32, f.cam.x2a84 as i8 as u32, 0, 0]));
                }
            }
            _ => {}
        }
    }
    // 0x219F78: none asked yet: a side's state 6 against the foe's 0xB (4 against 0xA) that it was in itself a frame
    // before (+0x2A20 + 0x20p +0x17), with its record's +0x11, asks for mode 1
    for p in 0..2 {
        if f.cam.x409 != 0 || f.cam.x7cc != 0 {
            break;
        }
        let (me, foe) = (f.sides[p].state, f.sides[p ^ 1].state);
        if f.cam.rec[p].b11 != 0 && matches!((me, foe), (6, 0xB) | (4, 0xA)) && f.cam.last[p].b17 == foe {
            f.cam.request(1, None);
        }
    }
    // 0x21A040: the records' +0x10 differing, a fighter's action listed at 0x440E50 flips the camera's side with a cut
    // when 0x22AC58 says so (mode 1, flags 1)
    if f.cam.rec[0].b10 != f.cam.rec[1].b10 {
        for p in 0..2 {
            let r = f.cam.rec[p];
            let a = u32::from(f.sides[p].action);
            if r.b11 != 0 && r.b10 != 0 && (0x44_0E50u32..).step_by(4).take(4096).map(|x| d.u32(x)).take_while(|&v| v != 0xFFFF).any(|v| v == a) && flips(f, c, g, p, f.cam.x7db) {
                let k = &mut f.cam;
                (k.x7cf, k.x7db) = (1, (k.x7db ^ 1) & 1);
                k.request(1, Some([1 << 16, 0, 0, 0, 0, 0]));
            }
        }
    }
}

/// 0x217D68: on stages 0, 8, 9, 0xB, 0xD, 0x10, 0x13, 0x18, 0x1A, 0x1F, 0x23 the triggers 0x4437F8 lists ({s8
/// character, kind, u16 program}) are off.
fn stage_ok(f: &Fight, c: &Common, a: u32, chr: u8) -> bool {
    if !matches!(f.e2e0, 0 | 8 | 9 | 0xB | 0xD | 0x10 | 0x13 | 0x18 | 0x1A | 0x1F | 0x23) {
        return true;
    }
    let d = &c.camera;
    for e in (0x4437F8..).step_by(4).take(256) {
        let ch = d.u8(e) as i8;
        if ch < 0 {
            break;
        }
        if i32::from(ch) == i32::from(chr) && d.u32(a + 0xC) == u32::from(d.u8(e + 1)) && d.u32(a + 0x10) == u32::from(d.u16(e + 2)) {
            return false;
        }
    }
    true
}

/// 0x21A188: a pending request takes over (mode 3: 0x21A2D8 takes the fighter (flags 1) and the program (flags 2:
/// [0x4335A4] + 4 index)); a new mode starts (+0x7CC).
fn pending(f: &mut Fight, c: &Common) {
    let k = &mut f.cam;
    let old = k.x7cb;
    if k.x409 != 0 {
        k.x7cb = k.x408;
        let h2 = (k.req[0] >> 16) as u16 as i16;
        if h2 != 0 && k.x7cb == 3 {
            if k.req[1] & 1 != 0 {
                k.x7dd = k.req[2] as u8;
            }
            if k.req[1] & 2 != 0 {
                let i = (k.req[3] as i32).max(0) as u32;
                k.x72c = c.camera.u32(c.camera.u32(0x4335A4).wrapping_add(4 * i));
            }
        }
        // 0x21A388
        if h2 != 0 && k.x7cb == 5 {
            if k.req[1] & 1 != 0 {
                k.x7dd = k.req[2] as u8;
            }
            if k.req[1] & 0x20 != 0 {
                k.x740 = k.req[3] as i32;
            }
        }
        // 0x21A338
        if h2 != 0 && k.x7cb == 4 {
            if k.req[1] & 0x20 != 0 {
                k.x790 = k.req[2] as i32;
            }
            if k.req[1] & 0x40 != 0 {
                k.x798 = k.req[3] as u16;
            }
            if k.req[1] & 8 != 0 {
                k.x79a = k.req[4] as u16;
            }
        }
        // 0x21A418
        if h2 != 0 && k.x7cb == 0xB {
            if k.req[1] & 1 != 0 {
                k.x7dd = k.req[2] as u8;
            }
            if k.req[1] & 2 != 0 {
                k.x76c = k.req[3] as i32;
            }
        }
        // shortcut: the other modes' setups (0x21A338..) are not ported
        if h2 == 1 {
            k.x7cc = 1;
        } else if h2 == 2 {
            k.x7cd = 1;
        }
        k.x409 = 0;
    }
    if old != k.x7cb {
        k.x7cc = 1;
    }
}

/// 0x2221E8 (mode 4, the match's opening view): over +0x790 frames the eye eases from the view kept (+0x70) to one
/// at 0x2217E0's distance along the fighters' way (behind with +0x798) above the ground, 0.925 up, and the field of
/// view to 35.5 degrees; the target the same from a quarter of the time in; then mode 1. shortcut: +0x79A set
/// (0x222234..) and a roll kept past half a turn (0x222890 / 0x222904, 0x371AA8) are not ported.
fn opening_mode(f: &mut Fight, g: &Ground) {
    let k = &mut f.cam;
    if k.x79a != 0 {
        return;
    }
    if k.x7cc != 0 {
        k.init();
        (k.x7b2, k.x7ca, k.x7c9, k.x7b0, k.x7b1, k.x7b3) = (1, 1, 1, 0, 1, 0);
        k.keep = View { eye: k.cur.eye, target: k.cur.target, fov: k.cur.fov, roll: k.cur.roll, ..k.keep };
        k.x794 = 0;
    }
    k.x790 = k.x790.max(1);
    k.x794 += 1;
    let (a, b) = (f.sides[0].pos, f.sides[1].pos);
    let d = distance(g, [a, b], 0, k.x7c0, f32::from_bits(0x3F1E_9D93));
    let half = 0.5f32;
    let w = &mut k.want;
    (w.target[0], w.target[2]) = ((a[0] + b[0]) * half, (a[2] + b[2]) * half);
    let h = g.height(w.target[0], w.target[2]);
    let top = if b[1] < a[1] { a[1] } else { b[1] };
    let over = if h + 1.8 < top { top - (h + 1.8) } else { 0.0 };
    w.target[1] = h + 0.925 + over * half;
    let (s, c) = (d * sin16(i32::from(f.e460)), d * cos16(i32::from(f.e460)));
    if k.x798 == 0 {
        (w.eye[0], w.eye[2]) = (w.target[0] + s, w.target[2] + c);
    } else {
        (w.eye[0], w.eye[2]) = (w.target[0] - s, w.target[2] - c);
    }
    let he = g.height(w.eye[0], w.eye[2]);
    w.eye[1] = if he < h { h } else { he } + 0.925;
    // the share eased by a half turn of cos: an angle of 180 degrees x the share, in doubles (0x3A38B0 / 0x3A3B58)
    let ease = |t: f32| {
        let t = if 1.0 < t { 1.0 } else { t };
        let t = if t < 0.0 { 0.0 } else { t };
        let a = (f64::from(t * 180.0) * 65536.0 / 360.0) as i32;
        cos16(a.wrapping_add(0x8000)) * half + half
    };
    let (all, n) = (k.x790 as f32, k.x794 as f32);
    let t = ease(n / (all * 0.75));
    let u = 1.0 - t;
    for j in 0..3 {
        k.cur.eye[j] = k.keep.eye[j] * u + k.want.eye[j] * t;
    }
    k.cur.roll = k.keep.roll * u;
    k.cur.fov = k.keep.fov * u + t * f32::from_bits(0x3F1E_9D93);
    let t = ease((n - all * 0.25) / (all * 0.75));
    let u = 1.0 - t;
    for j in 0..3 {
        k.cur.target[j] = k.keep.target[j] * u + k.want.target[j] * t;
    }
    if k.x790 <= k.x794 {
        k.request(1, None);
    }
}

/// 0x31FE88 and 0x320050. A blast suspends the normal emitters
/// for 50 ticks. The replay stores the pause before this tick's hit.
fn spray_five(f: &mut Fight) {
    let hit = if f.e4e1 == 3 {
        if let Some(r) = f.replay.played() {
            f.spray_pause = r.stage;
            r.flash >> 8 != 0 && f.replay.f3fe == 0
        } else {
            false
        }
    } else {
        if f.e4e1 == 0 && f.x081d != 0 {
            f.spray_pause = 0;
            f.water.blast = 0;
        }
        let by = f.sides.iter().position(|s| s.b40 == 4 || s.b63 == 2).map_or(0, |p| p as u16 + 1);
        if let Some(rec) = f.replay.newest_mut(f.e4e1, f.e2e2) {
            rec.stage = f.spray_pause;
            rec.flash = by << 8;
        }
        by != 0
    };
    if hit {
        f.spray_pause = 50;
        f.water.blast = 2;
    } else if f.e452 == 0 && f.water.blast != 0 {
        f.water.blast -= 1;
        if f.water.blast == 0 {
            // 0x320790: seven large pieces with three offsets and two
            // angles each. 0x320C80: seven offsets and two rolls per drop.
            for _ in 0..7 * 5 {
                f.rng_f();
            }
            f.water.drops.clear();
            for _ in 0..180 {
                for _ in 0..7 {
                    f.rng_f();
                }
                f.rand();
                let life = 25 + (f.rand() % 20) as u8;
                f.water.drops.push(life);
            }
        }
    }
    if f.e452 == 0 {
        if f.e4e1 != 3 {
            f.spray_pause = f.spray_pause.saturating_sub(1);
        }
        if f.water.blast == 0 {
            for _ in 0..f.water.drops.len() {
                f.rand();
            }
            f.water.drops.retain_mut(|life| {
                *life -= 1;
                *life > 0
            });
        }
    }
}

#[test]
fn danger_zone_suspends_stage_five_emitters_and_releases_the_spray() {
    let mut f = Fight { e2e0: 5, e4e1: 1, ..Default::default() };
    f.sides[0].b40 = 4;
    spray_five(&mut f);
    assert_eq!(f.spray_pause, 49);
    f.sides[0].b40 = 0;
    f.e452 = 1;
    spray_five(&mut f);
    assert_eq!(f.spray_pause, 49);
    f.e452 = 0;
    spray_five(&mut f);
    assert!(f.water.drops.is_empty());
    spray_five(&mut f);
    assert_eq!(f.water.drops.len(), 180);
    let mut expected = Fight::default();
    for _ in 0..1835 {
        expected.rand();
    }
    assert_eq!(f.rng, expected.rng);
    for _ in 0..47 {
        spray_five(&mut f);
    }
    assert_eq!(f.spray_pause, 0);
    assert!(f.water.drops.is_empty());
}

/// 0x31F418. Stage 5's lower floor shares the fight RNG. Each emitter
/// starts four sprites two frames apart. Their offsets change until age
/// 15. The first six emitters also draw a glow on the last 30 frames.
fn lower_five(f: &mut Fight) {
    let mut clocks = f.turbines;
    if f.e452 == 0 {
        for timer in &mut clocks {
            let n = *timer;
            if n == 0 {
                if f.rand().is_multiple_of(12) {
                    continue;
                }
                f.rand();
                f.rand();
                *timer = f.rand() % 120 + 30;
                for i in 0..4 {
                    if i < 3 {
                        f.rng_f();
                    }
                    f.rand();
                }
            } else {
                if n < 30 {
                    for age in [8, 6, 4] {
                        if 29 - n + age < 15 {
                            f.rng_f();
                        }
                    }
                }
                *timer = n - 1;
            }
        }
    }
    for &n in &clocks[..6] {
        if n <= 30 {
            f.rng_f();
        }
    }
    f.turbines = clocks;
}

/// 0x213B70. Film the falling fighter from below, then move to
/// ground level and cut back to the second fighter's descent.
fn lower_hall_camera(f: &mut Fight, g: &Ground) {
    let k = &mut f.cam;
    let p = (k.x786 & 1) as usize;
    let [x, y, z] = f.sides[p].pos;
    let [u, v, w] = f.sides[p ^ 1].pos;
    let [a, _, b] = f.sides[p].x1c00;
    let yaw = i32::from(f.e460) + if p == 0 { 0x8000 } else { 0 };
    if k.x7cc != 0 {
        k.init();
        (k.x7b0, k.x7b1, k.x7b2, k.x7b3, k.x7ca, k.x7c9, k.x7cf) = (0, 0, 1, 0, 1, 1, 1);
    }
    if f.replay.f3fe != 0 && (y - g.height(x, z)).min(v - g.height(u, w)) < 4.0 {
        k.request(1, None);
        return;
    }
    if k.x78a != k.x788 {
        f.fall_yaw = 0;
        let view = &mut k.cur;
        match k.x788 {
            0 => {
                let scale = if near(g, a, b).dist < 0.5 { 0.8 } else { 1.0 };
                view.eye = [a * scale, g.height(a, b) + 1., b * scale];
                view.target = [u + 3.25 * cos16(yaw), 16., w - 3.25 * sin16(yaw)];
                let sign = if a > 0. { 1. } else { -1. };
                view.roll = sign * 15. * PI / 180.;
                k.keep.roll = sign * (-0.3) * PI / 180.;
                view.fov = 65. * PI / 180.;
            }
            1 => {
                view.target = [x - 2. * cos16(yaw), 1.75, z + 2. * sin16(yaw)];
                let angle = yaw + if view.target[0] > 0. { 0xAAA } else { -0xAAA };
                view.eye = [view.target[0] + 5. * cos16(angle), 1.75, view.target[2] - 5. * sin16(angle)];
                view.roll = 0.;
                view.fov = f32::from_bits(0x3F1E_9D93);
                k.x7cf = 0;
            }
            2 => {
                view.eye = [a, g.height(a, b) + 1., b];
                view.target = [u, v, w];
                view.fov = 65. * PI / 180.;
                view.roll = 0.;
                k.x7cf = 1;
            }
            _ => {}
        }
        k.x78a = k.x788;
    }
    match k.x788 {
        0 => {
            k.cur.roll = (k.cur.roll + k.keep.roll).clamp(-0.34906587, 0.34906587);
            if y < 3.5 {
                k.x788 = 1;
            }
        }
        1 if f.fall_yaw > 32 && f.sides[p ^ 1].health != 0 => k.x788 = if v < 12.5 { 3 } else { 2 },
        2 if v < 3.5 => k.x788 = 3,
        3 => k.request(1, None),
        _ => {}
    }
    f.fall_yaw = f.fall_yaw.wrapping_add(1);
}

/// 0x213308 (mode 6, a fall to the lower floor): on its start (+0x7CC) the side falling (+0x786: +0x4C of side 0 / 1,
/// else 2), +0x788 0, +0x78A -1, a random number (0x2B45F0; with [64E4E0] 0 the side's record instead) and the
/// stage's view (0x612A50: stage 19's 0xD, none -1); then that view (0x612AF0), else mode 1 asked for; in the replay
/// mode 8 when mode 1 is next (0x21DE70). Stage 19's view (0x217150): on its start a cut to the fight's view
/// (0x220560), the side flipped (+0x7DB) when its eye (+0x38) is in a wall (0x305E90); then mode 1 asked for.
/// Stages 5 and 21 also have dedicated views. Remaining views fall back to mode 1.
fn fall_mode(f: &mut Fight, c: &Common, g: &Ground) {
    if f.cam.x7cc != 0 {
        let k = &mut f.cam;
        let falling = |i: usize| if matches!(f.e2e0, 13 | 42) { matches!(f.sides[i].state, 8..=11 | 15) } else { f.sides[i].b4c != 0 };
        k.x786 = i16::from(falling(0)) + 2 * i16::from(falling(1));
        if k.x786 == 0 {
            k.x786 = 3;
        }
        k.x786 -= 1;
        if f.e4e1 == 3 {
            if let Some(record) = f.replay.played() {
                k.x786 = i16::from(record.head[6] as i8);
            }
        }
        (k.x788, k.x78a) = (0, -1);
        if f.e4e0 != 0 {
            f.rand();
        }
        f.cam.x784 = match f.e2e0 {
            5 => 6,
            13 if f.e34e == 1 => 0,
            19 => 0xD,
            21 if f.e313 == 1 => 8,
            21 if f.e313 == 2 => 2,
            _ => -1,
        };
    }
    if f.cam.x784 == 0 {
        lower_hall_camera(f, g);
        return;
    }
    if matches!(f.cam.x784, 2 | 8) {
        // 0x214FB8: and 0x214A18: stage 21's first two descents. The camera follows
        // the other fighter and tracks the falling one or its landing spot.
        let k = &mut f.cam;
        let p = (k.x786 & 1) as usize;
        let s = &f.sides[p];
        let [x, y, z] = f.sides[p ^ 1].pos;
        let land = s.x1c00;
        if k.x7cc != 0 {
            k.init();
            (k.x7cf, k.x7b0, k.x7b1, k.x7b2, k.x7b3, k.x7c9, k.x7ca) = (1, 0, 0, 0, 0, 1, 1);
            k.cur.roll = 0.0;
            k.x788 = if k.x786 >= 2 || dist2(s.pos[0], s.pos[2], land[0], land[2]) < 0.5 { 2 } else { 0 };
            k.x78a = k.x788;
            if k.x784 == 2 {
                f.fall_yaw = 0;
            }
            k.cur.fov = if k.x788 == 0 || k.x784 == 2 { PI * 0.25 } else { f32::from_bits(0x3F1E_9D93) };
        }
        if k.x784 == 2 && k.x788 == 0 {
            if k.x7cc != 0 {
                k.cur.eye = [land[0] - 2.0, g.height(land[0], land[2]) + 0.3, land[2] + 6.0];
                k.cur.target = s.pos;
            }
            f.fall_yaw = f.fall_yaw.wrapping_add(1);
            let other = &f.sides[p ^ 1];
            if !matches!(other.state, 7..=9 | 0xF) && other.action == 0x33 && f.fall_yaw > i32::from(f.e3d0) / 2 {
                k.request(1, None);
                k.x7cf = 0;
            }
        } else if k.x784 == 2 {
            if k.x7cc != 0 {
                let [a, _, b] = s.pos;
                k.x7ce = 0;
                k.cur.eye = [a - 2.0, g.height(a, b) + 0.3, b + 5.0];
                k.cur.target = s.pos;
            }
            k.cur.target[1] = y;
        } else if k.x788 == 2 {
            k.cur.eye = [x + 1.0, y + 6.0, z];
            k.cur.target = [land[0], y, land[2]];
        } else {
            let yaw = if k.rec[0].b13 != 0 || k.rec[1].b13 != 0 { k.x2a80 } else { u32::from(f.e460) };
            let a = yaw.wrapping_add(if p == 0 { 0x8000 } else { 0 }) as i32;
            k.cur.eye = [x - cos16(a), y + 3.0, z + sin16(a)];
            k.cur.target = s.pos;
        }
        if y >= g.height(x, z) + 1.5 {
            return;
        }
    }
    if f.cam.x784 == 6 {
        // 0x216B18: orbit the other fighter at a fixed bearing. The eye follows
        // the lower floor while the fighter descends from the upper one.
        let k = &mut f.cam;
        let p = (k.x786 & 1) ^ 1;
        let [x, y, z] = f.sides[p as usize].pos;
        if k.x7cc != 0 {
            k.init();
            (k.x7b0, k.x7b1, k.x7b2, k.x7ca, k.x7c9, k.x7ce, k.x7cf) = (0, 1, 1, 1, 1, 1, 1);
            (k.xe0, k.xe4, k.xe8, k.xf0, k.xf4, k.xf8, k.x110, k.x114) = (0.0, 0.0, 0.0, 4.0, 0.0, 4.0, 0.0, 0.0);
            k.cur.roll = 0.0;
            k.cur.fov = f32::from_bits(0x3F1E_9D93);
            let bearing = i32::from(atan2(-z, x));
            let facing = i32::from(f.e460) + i32::from(p) * 0x8000;
            f.fall_yaw = bearing + if (facing - bearing) as i16 > 0 { -0x1555 } else { 0x1555 } + 0x4000;
        } else {
            k.x7cf = 0;
        }
        let a = f.fall_yaw + 0xC000;
        let h = y - g.height(x, z);
        let radius = h * 0.75 + 3.0;
        let (ex, ez) = (x + radius * cos16(a), z - radius * sin16(a));
        k.want.target = [x, y, z];
        k.cur.target[1] = y;
        k.cur.eye = [ex, g.height(ex, ez) + 1.25, ez];
        k.want.eye = k.cur.eye;
        if h >= 1.5 {
            return;
        }
    }
    if f.cam.x784 == 0xD && f.cam.x7cc != 0 {
        f.cam.x7cf = 1;
        fight_mode(f, c, g);
        let k = &mut f.cam;
        if g.wall(k.want.eye[0], k.want.eye[2]).kind >= 8 {
            (k.x7cf, k.x7db) = (1, k.x7db ^ 1);
        }
        fight_mode(f, c, g);
    }
    f.cam.request(1, None);
    if mode_of(&f.cam) == 1 && f.e4e1 == 3 && f.e2e0 != 0x15 {
        f.cam.request(8, None);
    }
}

/// 0x220560 (mode 1 by 0x220500): the fight's view: placed by the fighters (0x220748), its easing (0x2219B8), leaning
/// toward a fighter whose +0x15 is set.
fn fight_mode(f: &mut Fight, c: &Common, g: &Ground) {
    // shortcut: [64EF60] and [64E4DF] 2 (0x22050C / 0x220550) are not ported
    let k = &mut f.cam;
    if k.x7cc != 0 {
        let keep = k.x7cf;
        k.init();
        (k.x7cf, k.x7b2, k.x7d1, k.x7d2, k.x7ca, k.x7c9, k.x7ce, k.x7b0) = (keep, 1, 1, 1, 1, 1, 1, 1);
        (k.x7b1, k.x7b3, k.x410, k.x418, k.x414) = (0, 0, 0.0, 0, 0.0);
    } else {
        k.x7cf = 0;
    }
    if f.sides[0].sc.fcb0 != 0 || f.sides[1].sc.fcb0 != 0 || k.x7d9 != f.e2e0 {
        k.x7cf = 1;
    }
    k.want.yaw = k.cur.yaw;
    place_want(f, c, g);
    smoothing(f, g);
    let k = &mut f.cam;
    let (r0, r1) = (k.rec[0].b15 != 0, k.rec[1].b15 != 0);
    if r0 {
        k.x410 -= 0.02;
    }
    if r1 {
        k.x410 += 0.02;
    }
    if !r0 && !r1 {
        k.x410 = if 0.01 <= k.x410 {
            k.x410 - 0.01
        } else if k.x410 <= -0.01 {
            k.x410 + 0.01
        } else {
            0.0
        };
    }
    let v = if 0.1 < k.x410 { 0.1 } else { k.x410 };
    k.x410 = if v < -0.1 { -0.1 } else { v };
    let (a, b) = (f.sides[0].pos, f.sides[1].pos);
    k.want.target[0] += (b[0] - a[0]) * k.x410;
    k.want.target[2] += (b[2] - a[2]) * k.x410;
}

/// 0x220748: the wanted view by the fighters: turned by +0x418 (searched in steps of 0x88 when a wall or the stage's
/// pieces (0x21D5E8) come between the eye and a fighter), raised above the ground and the fighters' pelvises.
fn place_want(f: &mut Fight, c: &Common, g: &Ground) {
    let k = &mut f.cam;
    let v = ((k.x418.wrapping_sub(0x8000)) & 0xFFFF) - 0x8000;
    let mut base = v.clamp(-0x2AAA, 0x2AAA);
    k.x418 = base;
    let mut pos = [[0.0f32; 3]; 2];
    for (p, at) in pos.iter_mut().enumerate() {
        let (s, r) = (f.sides[p], f.cam.rec[p]);
        let q = if r.b12 != 0 && f.e4e1 != 3 { r.pos } else { s.pos };
        *at = [q[0], f.sides[p].sk.joints_was[0][0][1], q[2]];
    }
    let k = &mut f.cam;
    (k.want.fov, k.want.roll) = (f32::from_bits(0x3F1E_9D93), 0.0);
    let any_b19 = (0..2).any(|p| k.last[p].b19 != 0 && k.last[p].b1a >= 2 && f.sides[p].b5d == 0);
    if base.abs() < 0x2001 {
        k.x414 -= 0.1;
    } else {
        base = turn_back(f, c, g, pos, base);
    }
    let k = &mut f.cam;
    let h = if 3.0 < k.x414 { 3.0 } else { k.x414 };
    k.x414 = if h < 0.0 { 0.0 } else { h };
    place(f, g, pos);
    let w = near(g, f.cam.want.eye[0], f.cam.want.eye[2]);
    let first = w.dist;
    let mut blocked = wall(w.kind) && !(1.25 < w.dist);
    if !seen(f, c) {
        blocked = true;
    }
    // the turn at `x418`: the nearest wall's distance from the eye
    let at = |f: &mut Fight, x418: i32| {
        f.cam.x418 = x418;
        place(f, g, pos);
        near(g, f.cam.want.eye[0], f.cam.want.eye[2]).dist
    };
    if blocked {
        let (mut x8c, mut x98, mut step) = (false, false, 0);
        // the turns either way (the one turned to: +0x84, the search's way: +0x94, +0x88 the far side free)
        let (x84, mut x88, x94, a, b) = if base == 0 {
            let (a, b) = (at(f, 0x2000), at(f, -0x2000));
            let x84 = b < a;
            // (0x220F54: never in the traces; +0x8C is the segments' result there, 1 here)
            x8c = a < first && b < first;
            (x84, 0.25 < if x84 { a } else { b }, x84, a, b)
        } else {
            let x84 = 0 < base;
            let a = at(f, if x84 { 0x2000 } else { -0x2000 });
            let b = at(f, 0);
            (x84, 0.25 < a && !any_b19, if x84 { b <= a } else { !(b <= a) }, a, b)
        };
        if a < 0.25 && b < 0.25 {
            f.cam.x418 = if x84 { 0x2AAA } else { -0x2AAA };
            x88 = false;
            place(f, g, pos);
            (x98, x8c) = (true, true);
        }
        let (mut d74, mut ok) = (-1.25f32, true);
        for _ in 0..0x100 {
            if (!(d74 < 1.25) && ok) || x98 {
                break;
            }
            step += if x94 { 0x88 } else { -0x88 };
            d74 = at(f, base + step);
            ok = seen(f, c);
            let mut s5 = f.cam.x418;
            if !ok && 0x2001 <= s5.abs() {
                x8c = true;
            }
            if x88 && ok && f.e45c < 4.0 && 0x2001 <= s5.abs() {
                f.cam.x418 = if x84 { 0x2000 } else { -0x2000 };
                x8c = true;
                place(f, g, pos);
                s5 = f.cam.x418;
            }
            if 0x2001 <= s5.abs() {
                x8c = true;
            }
            if (x84 && s5 < 0) || (!x84 && 0 < s5) {
                f.cam.x418 = 0;
                place(f, g, pos);
                x8c = true;
            }
            if x8c {
                break;
            }
        }
    } else if base != 0 {
        let v = if 0 < base { (base - 0x88).max(0) } else { (base + 0x88).min(0) };
        if at(f, v) < 1.5 {
            f.cam.x418 = base;
        }
        if f.cam.x418 == base {
            place(f, g, pos);
        }
    }
    let k = &mut f.cam;
    let h = g.height(k.want.target[0], k.want.target[2]);
    let (y0, y1) = (f.sides[0].sk.joints[2][1], f.sides[1].sk.joints[2][1]);
    let top = if y1 < y0 { y0 } else { y1 };
    let lo = h + 1.8;
    let over = if lo < top { top - lo } else { 0.0 };
    k.want.target[1] = (h + 0.925) + over * 0.6;
    let mut y = g.height(k.want.eye[0], k.want.eye[2]) + k.x414;
    if y < h {
        y = h;
    }
    k.want.eye[1] = y + 0.925;
}

/// 0x220934: a turn past 0x2000: the view from the other side (its flag +0x7DB / +0x7DC turned) straight on, else
/// turned 0x2000 the other way from this side; taken when the eye is off the walls (0x307CD8 below 8, or 1.5 from
/// one and seeing both fighters): a cut (+0x7CF 1, +0x414 0; the other side's also +0x3C0 0 and +0x3C4 marked).
/// Else the turn kept and +0x414 0.1 more. The turn the search then starts from.
fn turn_back(f: &mut Fight, c: &Common, g: &Ground, pos: [[f32; 3]; 2], base: i32) -> i32 {
    let t0 = f.cam.rec[0].b13 != 0 || f.cam.rec[1].b13 != 0;
    let flip = |k: &mut Camera| {
        let s = if t0 { &mut k.x7dc } else { &mut k.x7db };
        *s = u8::from(*s == 0);
    };
    let free = |f: &mut Fight, x418: i32, any: bool| {
        f.cam.x418 = x418;
        place(f, g, pos);
        let w = near(g, f.cam.want.eye[0], f.cam.want.eye[2]);
        w.kind < 8 && any || 1.5 < w.dist && seen(f, c)
    };
    flip(&mut f.cam);
    let other = free(f, 0, true) || free(f, 0x2000, false) || free(f, -0x2000, false);
    flip(&mut f.cam);
    let k = &mut f.cam;
    if other {
        flip(k);
        (k.x418, k.x414, k.x7cf, k.x3c0) = (0, 0.0, 1, 0);
        if let Some(b) = k.x3c4.get_mut(k.x3c2 as usize) {
            *b = 1;
        }
        return 0;
    }
    let turn = if 0 < base { -0x2000 } else { 0x2000 };
    if free(f, turn, false) {
        (f.cam.x7cf, f.cam.x414) = (1, 0.0);
        return turn;
    }
    (f.cam.x418, f.cam.x414) = (base, f.cam.x414 + 0.1);
    base
}

/// 0x220E48 / 0x221158: whether the wanted eye sees both fighters past the stage's pieces (0x21D5E8).
fn seen(f: &Fight, c: &Common) -> bool {
    let eye = [f.cam.want.eye[0], f.cam.want.eye[2]];
    (0..2).all(|p| clear(f, c, eye, [f.sides[p].pos[0], f.sides[p].pos[2]]))
}

/// 0x21D5E8: no piece of the stage's (0x4431D8 + 8 stage: {pieces, s16 count, s16 1: by [64E32D]}; a piece 0x14
/// bytes: two points (x, z) and +0x10 its [64E32D]) crosses the way from `a` to `b` (0x21FEF8).
fn clear(f: &Fight, c: &Common, a: [f32; 2], b: [f32; 2]) -> bool {
    let d = &c.camera;
    let t = 0x4431D8 + 8 * u32::from(f.e2e0);
    let (list, n, by) = (d.u32(t), d.u16(t + 4) as i16, d.u16(t + 6) as i16);
    (0..n.max(0) as u32).map(|i| list.wrapping_add(0x14 * i)).all(|s| (by != 0 && d.u32(s + 0x10) != u32::from(f.e32d)) || !crosses(a, b, [d.f32(s), d.f32(s + 4)], [d.f32(s + 8), d.f32(s + 12)]))
}

/// 0x21FEF8: whether lines `a`-`b` and `c`-`d` meet at an x within both segments' x ranges.
fn crosses(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    let (bz, bx, dx, dz) = (b[1] - a[1], b[0] - a[0], d[0] - c[0], d[1] - c[1]);
    let det = bz * dx - bx * dz;
    if det == 0.0 {
        return false;
    }
    let x = dx * ((bx * (c[1] - a[1]) + bz * (a[0] - c[0])) / det) + c[0];
    let (lo, hi) = if a[0] < b[0] { (a[0], b[0]) } else { (b[0], a[0]) };
    let (lo2, hi2) = if c[0] < d[0] { (c[0], d[0]) } else { (d[0], c[0]) };
    lo <= x && x <= hi && lo2 <= x && x <= hi2
}

/// 0x221440: the wanted view's target and eye (x, z) and yaw by the fighters at `p` (0x221540).
fn place(f: &mut Fight, g: &Ground, p: [[f32; 3]; 2]) {
    let k = &f.cam;
    let t0 = k.rec[0].b13 != 0 || k.rec[1].b13 != 0;
    let side = if t0 { k.x7dc } else { k.x7db };
    let way = if t0 { k.x2a80 as i32 } else { i32::from(f.e460) };
    let (mind, fov, fin_yaw) = (k.x7c0, k.fin.fov, k.fin.yaw);
    let s1 = {
        let v = k.x418 & 0xFFFF;
        if 0x8000 < v {
            v - 0x10000
        } else {
            v
        }
    };
    let mid = [(p[0][0] + p[1][0]) * 0.5, (p[0][2] + p[1][2]) * 0.5];
    // 0x221968: the yaw
    let s2 = if !(0.25 <= f.e45c) && !t0 { fin_yaw } else { (if side != 0 { way.wrapping_sub(0x8000) & 0xFFFF } else { way & 0xFFFF }) + s1 };
    let d = distance(g, p, s1, mind, fov);
    let mut t = [mid[0], mid[1]];
    let mut e = [t[0] + d * sin16(s2), t[1] + d * cos16(s2)];
    if s1 != 0 {
        let a = s1.abs() - 0x2000;
        let v = if ((a % 0x8000) & 0xFFFF) < 0x4000 { cos16(s1) } else { sin16(s1) };
        let l = f.e45c * 0.5 * v;
        let l = (if l < 0.0 { 0.0 - l } else { l }) * 0.25;
        let (cs, sn) = (cos16(s2), sin16(s2));
        if 0 < s1 {
            (t[0], t[1], e[0], e[1]) = (t[0] + l * cs, t[1] - l * sn, e[0] + l * cs, e[1] - l * sn);
        } else {
            (t[0], t[1], e[0], e[1]) = (t[0] - l * cs, t[1] + l * sn, e[0] - l * cs, e[1] + l * sn);
        }
    }
    let k = &mut f.cam;
    (k.want.target[0], k.want.yaw, k.want.target[2], k.want.eye[0], k.want.eye[2]) = (t[0], s2, t[1], e[0], e[1]);
}

/// 0x2217E0: the eye's distance: the fighters' (by cos of the turn `s1`, at least 0.7071) + 0.75 fit in the field of
/// view, or twice the height their tops pass 1.8 by (+ 1.8); at least `mind`, at most 12.
fn distance(g: &Ground, p: [[f32; 3]; 2], s1: i32, mind: f32, fov: f32) -> f32 {
    let mid = [(p[0][0] + p[1][0]) * 0.5, (p[0][2] + p[1][2]) * 0.5];
    let mut d = dist2(p[0][0], p[0][2], p[1][0], p[1][2]);
    let c = cos16(s1);
    let k = f32::from_bits(0x3F35_04F3);
    d = if c < k { d * k } else { d * c };
    d += 0.75;
    let t = tan(fov * 0.5);
    let w = doa2::vmath::div(d * f32::from_bits(0x3F70_A3D7) * 0.5, t);
    let top = if p[1][1] < p[0][1] { p[0][1] } else { p[1][1] } - g.height(mid[0], mid[1]);
    let e = if 1.8 < top { top - 1.8 } else { 0.0 };
    let h = (e + e) + 1.8;
    let mut r = if h < w { w } else { h };
    if r < mind {
        r = mind;
    }
    if 12.0 < r {
        12.0
    } else {
        r
    }
}

/// 0x2219B8: the easing's divisors: the eye's by how far the view is from the wanted one (24 / 48, 8 too near or
/// side on), the target height's by whether it is above the ground's (4 / 16).
fn smoothing(f: &mut Fight, g: &Ground) {
    let k = &mut f.cam;
    let (w, c) = (k.want, k.cur);
    let f20 = dist2(w.target[0], w.target[2], w.eye[0], w.eye[2]);
    let f21 = dist2(c.target[0], c.target[2], c.eye[0], c.eye[2]);
    let f2 = dist2(w.eye[0], w.eye[2], c.eye[0], c.eye[2]);
    let mut d = f20 - f21;
    if d < 0.0 {
        d = -d;
    }
    let mut to = if 0.5 < d || f21 < k.x7c0 || 2.6 < f2 { 24.0 } else { 48.0 };
    if f21 < k.x7c0 * 0.75 {
        to = 8.0;
    }
    let a = (i32::from(f.e460).wrapping_sub(c.yaw) & 0xFFFF) % 0x8000;
    if if a >= 0x4000 { a - 0x4000 < 0x2000 } else { 0x4000 - a < 0x2000 } {
        to = 8.0;
    }
    approach(&mut k.xe0, to, 0.0, 12.0, 8.0);
    (k.xe4, k.xe8, k.xf8, k.xf0, k.x10c) = (24.0, k.xe0, 4.0, 4.0, 4.0);
    (k.x110, k.x114, k.x108, k.x100, k.x104) = (16.0, 16.0, 16, 16, 16);
    let up = k.want.target[1] - (g.height(k.want.target[0], k.want.target[2]) + 0.925);
    approach(&mut k.xf4, if 0.2 < up { 4.0 } else { 16.0 }, 0.0, 12.0, 8.0);
}

/// The roll kept in (-pi, pi].
fn wrap(r: f32) -> f32 {
    let two = f32::from_bits(0x40C9_0FDB);
    let mut r = r - ((r / two) as i32 as f32) * two;
    if r <= -PI {
        r += two;
    }
    if PI < r {
        r -= two;
    }
    r
}

/// 0x21A4D0: the view eased to the wanted one (+0x7CA 1: the eye and target around the wanted ones by their
/// distance, the heights, field of view and roll each by its divisor; 0: the target so, the angles and distance),
/// +0x7CF a cut. shortcut: the other kinds.
fn ease(k: &mut Camera) {
    if k.x7ce == 0 {
        return;
    }
    k.cur.roll = wrap(k.cur.roll);
    k.want.roll = wrap(k.want.roll);
    k.cur.angles(k.x7c9);
    k.want.angles(k.x7c9);
    if k.x7cf == 0 && k.x7ca == 1 {
        let max = 0.4;
        // around the wanted point by the distance eased
        let around = |c: [f32; 3], w: [f32; 3], dz: f32, div: f32| {
            let a = atan2(w[2] - c[2], c[0] - w[0]).into();
            let mut d = dist2(w[0], w[2], c[0], c[2]);
            approach(&mut d, 0.0, dz, div, max);
            [w[0] + d * cos16(a), c[1], w[2] - d * sin16(a)]
        };
        k.cur.eye = around(k.cur.eye, k.want.eye, k.x118, k.xe0);
        k.cur.target = around(k.cur.target, k.want.target, k.x128, k.xf0);
        approach(&mut k.cur.eye[1], k.want.eye[1], k.x11c, k.xe4, max);
        approach(&mut k.cur.target[1], k.want.target[1], k.x12c, k.xf4, max);
        approach(&mut k.cur.fov, k.want.fov, k.x148, k.x110, f32::from_bits(0x3C0E_FA35));
        approach(&mut k.cur.roll, k.want.roll, k.x14c, k.x114, f32::from_bits(0x3CE4_C389));
    } else if k.x7cf == 0 && k.x7ca == 0 {
        // 0x21A77C: the target around the wanted one, the angles, +0x28 and the distance each by its divisor
        let max = 0.4;
        let (c, w) = (k.cur.target, k.want.target);
        let a = atan2(w[2] - c[2], c[0] - w[0]).into();
        let mut d = dist2(w[0], w[2], c[0], c[2]);
        approach(&mut d, 0.0, k.x144, k.xf0, max);
        k.cur.target[0] = w[0] + d * cos16(a);
        k.cur.target[2] = w[2] - d * sin16(a);
        turn_to(&mut k.cur.pitch, k.want.pitch, k.x138, k.x100 as f32, 0xB6);
        turn_to(&mut k.cur.yaw, k.want.yaw, k.x13c, k.x104 as f32, 0x2D8);
        turn_to(&mut k.cur.x28, k.want.x28, k.x140, k.x108 as f32, 0);
        approach(&mut k.cur.dist, k.want.dist, k.x144, k.x10c, 0.5);
        approach(&mut k.cur.target[1], k.want.target[1], k.x12c, k.xf4, max);
        approach(&mut k.cur.fov, k.want.fov, k.x148, k.x110, f32::from_bits(0x3C0E_FA35));
        approach(&mut k.cur.roll, k.want.roll, k.x14c, k.x114, f32::from_bits(0x3CE4_C389));
    } else if k.x7cf != 0 {
        // 0x21A648: a cut to the wanted view (+0x7CA 0: the target and angles, 1: the eye and target, else the eye
        // and angles)
        let (c, w) = (&mut k.cur, k.want);
        match k.x7ca {
            0 => (c.target, c.pitch, c.yaw, c.x28, c.dist) = (w.target, w.pitch, w.yaw, w.x28, w.dist),
            1 => (c.eye, c.target) = (w.eye, w.target),
            _ => (c.eye, c.pitch, c.yaw, c.x28, c.dist) = (w.eye, w.pitch, w.yaw, w.x28, w.dist),
        }
        (c.fov, c.roll) = (w.fov, w.roll);
    }
    k.cur.angles(k.x7ca);
}

/// 0x21ACC8: an eye nearer than 3.5 put back at 3.5 once it has been that far (+0x7B4): along the view (+0x7C9 1),
/// the distance alone (0).
fn keep_out(k: &mut Camera) {
    let (d, was) = (k.cur.dist, k.x7b4);
    if k.x7c9 == 0 && d < 3.5 && k.x7b0 != 0 && k.x7b4 != 0 {
        k.cur.dist = 3.5;
    }
    if k.x7c9 == 1 && d < 3.5 && k.x7b0 != 0 && k.x7b4 != 0 {
        let (e, t) = (k.cur.eye, k.cur.target);
        k.cur.dist = 3.5;
        k.cur.eye = [(e[0] - t[0]) * 3.5 / d + t[0], (e[1] - t[1]) * 3.5 / d + t[1], (e[2] - t[2]) * 3.5 / d + t[2]];
    }
    k.x7b4 = u8::from(was != 0 || 3.5 <= k.cur.dist);
}

/// 0x21AB00: the shake asked (+0x3EB, 0x21E610) started: its sequence (0x3B8CB8 + 4 index, words of 1/10000 m, 0xFFFF
/// the end), looped (asked 0x11.. as 8 less), sideways (5..8, 0xD..0x10).
fn shake(k: &mut Camera, c: &Common) {
    let d = &c.camera;
    let reset = |k: &mut Camera| (k.x3ea, k.x3eb, k.x3e9, k.shake, k.x3ec, k.x3ed) = (0, 0x19, 0, 0, 0, 0);
    if k.shake != 0 {
        k.shake = k.shake.wrapping_add(4);
    }
    let v = k.x3eb;
    if v != 0x19 && v != k.x3ea as i8 {
        if v == 0 {
            reset(k);
        } else {
            let mut a2 = v;
            if v < 0x11 {
                k.x3ec = 0;
            } else {
                (k.x3ec, a2) = (1, v - 8);
            }
            let side = matches!(a2 as u8, 5..=8 | 0xD..=0x10);
            (k.x3eb, k.x3e9, k.x3ea) = (0x19, u8::from(side), a2 as u8);
            let a0 = i32::from(a2);
            let i = if a0 < 5 {
                a0
            } else if a0 < 0xD {
                a0 - 4
            } else if a0 <= 16 {
                a0 - 8
            } else {
                0
            };
            k.x3ed = i as u8;
            // [64DDE0]: the sequences, 9
            if (0..9).contains(&i) {
                k.shake = d.u32(0x3B8CB8 + 4 * i as u32);
            } else {
                reset(k);
            }
        }
    }
    if k.x3ea >= 0x19 {
        reset(k);
    }
    if k.shake != 0 && d.u32(k.shake) == 0xFFFF {
        if k.x3ec != 0 {
            k.shake = d.u32(0x3B8CB8 + 4 * u32::from(k.x3ed));
        } else {
            (k.x3ed, k.shake, k.x3e9, k.x3ea, k.x3ec) = (0, 0, 0, 0, 0);
        }
    }
}

/// 0x21ADF0 / 0x21B040's wall check (+0x7B1): whether a wall (0x306EC0) stands between the final target and eye.
fn walled(k: &Camera, g: &Ground) -> bool {
    let (e, t) = (k.fin.eye, k.fin.target);
    let (dx, dz) = (e[0] - t[0], e[2] - t[2]);
    let d = madd(dx * dx, dz, dz).sqrt();
    g.wall(t[0], t[2]).kind >= 9 || g.first_hit(t[0], t[2], atan2(dx, dz).into(), 1).1 < d
}

/// 0x21B040 (with 0x21ADF0 before it): the shake added to the final view, its walls checked and its eye kept above the
/// stage's floor (0x217C70) + 0.3.
fn floors(f: &mut Fight, c: &Common, g: &Ground) {
    let k = &mut f.cam;
    if k.x7b2 != 0 {
        let y = g.height(k.fin.eye[0], k.fin.eye[2]) + 0.3;
        k.fin.eye[1] = if y < k.fin.eye[1] { k.fin.eye[1] } else { y };
    }
    // shortcut: an eye a wall hides (+0x7B1, 0x21AED8 / 0x21AF34: put before it) and +0x7B3 are not ported
    let _ = k.x7b1 != 0 && walled(k, g);
    let mut a = 0.0f32;
    if k.shake != 0 {
        a = (c.camera.u32(k.shake) as i32 as f32) / 10000.0;
    }
    if k.x3e8 == 0 {
        a = 0.0;
    }
    let (mut ox, mut oy, mut oz) = (0.0f32, 0.0f32, 0.0f32);
    if a != 0.0 {
        if k.x3e9 == 0 {
            oy = a + 0.0;
        } else {
            // 0x21B0D4: sideways, across the view's way
            let (x, z) = (a * cos16(k.fin.yaw), a * sin16(k.fin.yaw));
            (ox, oz) = (0.0 + (x + x), 0.0 - (z + z));
        }
    }
    k.fin.eye[1] += oy;
    k.fin.eye[0] += ox;
    k.fin.target[0] += ox;
    k.fin.target[1] += oy;
    k.fin.eye[2] += oz;
    k.fin.target[2] += oz;
    // shortcut: modes 0xB..0xD (0x21B174), the wall (0x21B24C / 0x21B2AC) and +0x7B3 are not ported
    let _ = k.x7b1 != 0 && walled(k, g);
    if k.x7b2 != 0 {
        let y = floor(f.e2e0, g, k.fin.eye[0], k.fin.eye[2]) + 0.3;
        k.fin.eye[1] = if y < k.fin.eye[1] { k.fin.eye[1] } else { y };
    }
}

/// 0x217C70: the stage's floor under (`x`, `z`) for the camera (table 0x612B40; -10000 none).
fn floor(stage: u8, g: &Ground, x: f32, z: f32) -> f32 {
    let round = |k: f32| ((x * x + 0.0) + z * z).sqrt() * 0.5 / k + 1.0;
    match stage {
        1 | 15 | 34 => 1.0,
        16 | 26 | 35 => f32::from_bits(0x3FA7_AE14),
        24 => f32::from_bits(0x3FAC_CCCC),
        12 => 1.5,
        37 => round(9.5),
        39 => round(10.5),
        38 | 44 => g.height(x, z) + 0.3,
        _ => -10000.0,
    }
}

/// 0x21B9F0: the side flags (+0x7DB the camera's yaw against the fighters' way [64E460], +0x7DC against +0x2A80); a
/// change drops the turn +0x418; the frames +0x3C0 / +0x3C2.
fn sides(f: &mut Fight) {
    let k = &mut f.cam;
    let yaw = k.cur.yaw;
    k.x7db = u8::from((yaw.wrapping_sub(i32::from(f.e460) - 0x4000) & 0xFFFF) > 0x8000);
    k.x7dc = u8::from((yaw.wrapping_sub(k.x2a80 as i32 - 0x4000) & 0xFFFF) > 0x8000);
    let t0 = k.rec[0].b13 != 0 || k.rec[1].b13 != 0;
    if k.x851 != k.x7db {
        k.x41c = u8::from(0x2001 <= k.x418.abs());
        if f.e4df == 2 || (f.ef60 != 0 && f.ef62 != 0) {
            if k.x418 as f32 != 0.0 {
                let v = (if 0.0 < k.x418 as f32 { -0x2000 } else { 0x2000 }) * 3;
                k.x418 = (if v < 0 { v + 3 } else { v }) >> 2;
            }
        } else if !t0 {
            k.x418 = 0;
        }
    }
    if k.x41c != 0 && k.x418.abs() < 0x2000 {
        k.x41c = 0;
    }
    if f.e452 == 0 {
        k.x3c2 = k.x3c2.wrapping_add(1);
        k.x3c0 = k.x3c0.wrapping_add(1);
    }
    if k.x3c2 >= 0x20 {
        k.x3c2 = 0;
    }
    if let Some(b) = k.x3c4.get_mut(k.x3c2 as usize) {
        *b = 0;
    }
    if k.x3c0 == i16::MAX {
        k.x3c0 = 0x7FFE;
    }
    if k.x3c0 < 0 {
        k.x3c0 = 0;
    }
}

/// 0x21BBC8: the globals the game reads (0x21E068), the phase kept, the views before, the eye's wall counter, the
/// fighters' copies.
fn end(f: &mut Fight, g: &Ground) {
    let k = &mut f.cam;
    let v = k.fin;
    k.e470 = (v.roll * 32768.0 / PI) as i32;
    (k.e480, k.e490, k.e468, k.e46c) = (v.eye, v.target, v.pitch, v.yaw);
    k.e4a0 = v.fov * 180.0 / PI;
    (f.e45a, k.e464, k.e465) = (k.x7db, k.x7cb, k.x3ea);
    (k.x7d5, k.x7d6, k.x7d8, k.x7d9, k.x7d7, k.x7da) = (f.e4e1, f.e308, f.e312, f.e2e0, f.e4e0, f.e4f1);
    k.x7de = u8::from(f.sides[0].sc.fcb0 != 0 || f.sides[1].sc.fcb0 != 0);
    (k.x850, k.x851) = (k.x7cb, k.x7db);
    k.was = [k.cur, k.was[0]];
    let w = near(g, v.eye[0], v.eye[2]);
    k.x7c6 = if wall(w.kind) && w.dist < 0.3 { (k.x7c6 + 1).min(0x4000) } else { 0 };
    // 0x21BE5C: the replay's record (not with [64E4DF] 0 / 2): the camera kind +6 (mode 6's +0x786 & 3, 0x90 mode
    // 0xF, 0xA0 mode 7 with +0xE its followed side, 0xFF else), [64FBD8] / [64FBD9], either +0x13, +0x2A80, the
    // +0x15s. shortcut: the kind 0x80 (a fighter's +0x12, the tag modes: the final view's points x 1000) is not ported
    if !matches!(f.e4df, 0 | 2) && f.e4e1 < 3 {
        let (b13, x2a80, b15) = (u8::from(k.rec[0].b13 != 0 || k.rec[1].b13 != 0), k.x2a80 as u16, [k.rec[0].b15, k.rec[1].b15]);
        let (kind, side, fbd8) = (
            match k.x7cb {
                6 => k.x786 as u8 & 3,
                0xF => 0x90,
                7 => 0xA0,
                _ => 0xFF,
            },
            k.x7dd & 1,
            [f.sides[0].fbd8, f.sides[1].fbd8],
        );
        if let Some(h) = f.replay.newest_mut(f.e4e1, f.e2e2).map(|r| &mut r.head) {
            h[6] = kind;
            (h[7], h[8], h[9], h[0xC], h[0xD]) = (fbd8[0], fbd8[1], b13, b15[0], b15[1]);
            [h[0xA], h[0xB]] = x2a80.to_le_bytes();
            if kind == 0xA0 {
                h[0xE] = side;
            }
        }
    }
    let k = &mut f.cam;
    for p in 0..2 {
        let (s, r) = (f.sides[p], k.rec[p]);
        k.last[p] = Last { pos: s.pos, h10: s.health, h12: s.action, b14: s.b0, b15: s.b3e, b16: s.b5a, b17: s.state, b18: r.b10, b19: s.b5d, b1a: s.b5e, b1b: r.b12 };
    }
    (k.x2a74, k.x2a88) = (0, 1);
}

/// 0x222D80 (mode 5, a throw's or hold's view for +0x740 frames): at the start the two points of the followed fighter
/// +0x7DD's record (0x21DAA8, in its space) or both fighters, off the walls (0x305E90), looked at side on from the side
/// with more room (0x307CD8: the turn back when a wall stands within 4 on the way there), kept at a quarter when that
/// is nearer than 1/8 turn; every frame the target between the fighters, the pitch and yaw turned from the kept view's
/// to the wanted one's and the distance eased as the frames run out; then mode 1 (also on +0x7C6 5..); with a jump start
/// the record's space is at its point (0x52FE20 + 0x1C side) and turned the way between the two.
fn throw_mode(f: &mut Fight, c: &Common, g: &Ground) {
    let pos = [f.sides[0].pos, f.sides[1].pos];
    let mid = |y: bool| [(pos[0][0] + pos[1][0]) * 0.5, if y { (pos[0][1] + pos[1][1]) * 0.5 } else { 0.0 }, (pos[0][2] + pos[1][2]) * 0.5];
    let k = &mut f.cam;
    if k.x7cc != 0 {
        k.init();
        (k.x7b2, k.x7b0, k.x7b1, k.x7b3) = (1, 0, 0, 0);
        let v = k.cur;
        k.keep = View { target: v.target, pitch: v.pitch - 0xE38, yaw: k.fin.yaw, dist: v.dist, fov: v.fov, roll: v.roll, ..k.keep };
        k.x744 = k.x740;
        let who = usize::from(k.x7dd & 1);
        let (s, d) = (&f.sides[who], &c.camera);
        let rec = record(d, s.chr, s.action);
        let (mut a, mut b) = (pos[0], pos[1]);
        if rec != 0 {
            // with a jump start ([52FE3A + 0x1C side], not with [64FCB0 / 1]) its point and the way between the two
            let fcb = f.sides[0].sc.fcb0 != 0 || f.sides[1].sc.fcb0 != 0;
            let jump = !fcb && (f.sides[0].sc.x2fe3a != 0 || f.sides[1].sc.x2fe3a != 0);
            let pt = |s: &doa2::commands::Side| if jump && s.sc.x2fe3a != 0 { [s.sk.shift[0], s.pos[1], s.sk.shift[1]] } else { s.pos };
            let q = [pt(&f.sides[0]), pt(&f.sides[1])];
            let yaw = if jump { u32::from(atan2(q[0][2] - q[1][2], q[1][0] - q[0][0])) } else { u32::from(f.e460) };
            let p = q[who];
            let mut m = Mat::IDENTITY;
            m.translate([p[0], g.height(p[0], p[2]), p[2]]);
            m.rot_y((if k.x7dd != 0 { yaw.wrapping_sub(0x4000) } else { yaw + 0x4000 } & 0xFFFF) as i32);
            if s.b3a != 0 {
                m.scale([-1.0, 1.0, 1.0]);
            }
            let at = |o: u32| m.point([d.f32(rec + o), d.f32(rec + o + 4), d.f32(rec + o + 8)]);
            (a, b) = if k.x7dd == 0 { (at(0x10), at(0x20)) } else { (at(0x20), at(0x10)) };
            k.x740 = i32::from(d.u16(rec + 6) as i16);
            k.x744 = k.x740;
        }
        if f.ef60 == 0 {
            for p in [&mut a, &mut b] {
                let w = g.wall(p[0], p[2]);
                if w.kind >= 8 {
                    let t = (w.angle as i32).wrapping_add(0x4000);
                    p[0] += w.dist * cos16(t);
                    p[2] -= w.dist * sin16(t);
                }
            }
        }
        let m = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, (a[2] + b[2]) * 0.5];
        let dist = distance(g, [a, b], 0, k.x7c0, k.cur.fov);
        let s1 = i32::from(atan2(-(b[2] - a[2]), b[0] - a[0])).wrapping_sub(0x4000) & 0xFFFF;
        // the eye at `dist` from the middle along `t`
        let along = |t: i32| [m[0] + (dist * cos16(t) + 0.0), m[1], m[2] + (0.0 - dist * sin16(t))];
        let (c1, c2) = (along(s1), [m[0] - (dist * cos16(s1) + 0.0), m[1], m[2] - (0.0 - dist * sin16(s1))]);
        let w1 = near(g, c1[0], c1[2]);
        let w2 = near(g, c2[0], c2[2]);
        let mut eye = c1;
        if wall(w2.kind) {
            if w1.dist < w2.dist {
                eye = c2;
            }
            if w1.dist < 1.0 && w2.dist < 1.0 {
                // (the game turns the way by 0x8000 for the farther side, but only for these)
                let s1 = if w1.dist < w2.dist { s1 + 0x8000 } else { s1 };
                let (c3, c4) = (along(s1 + 0x1555), along(s1 - 0x1555));
                let (w3, w4) = (near(g, c3[0], c3[2]), near(g, c4[0], c4[2]));
                eye = if w4.dist <= w3.dist { c3 } else { c4 };
            }
        }
        let k = &mut f.cam;
        (k.want.target[0], k.want.target[2]) = (m[0], m[2]);
        k.want.target[1] = g.height(m[0], m[2]) + f32::from_bits(0x3F6C_CCCD);
        k.want.pitch = 0;
        k.want.yaw = i32::from(atan2(eye[0] - m[0], eye[2] - m[2]));
        (k.want.fov, k.want.dist, k.want.roll) = (f32::from_bits(0x3F1E_9D93), dist, 0.0);
        let mut turn = ((k.want.yaw - k.keep.yaw + 0x8000) & 0xFFFF) - 0x8000;
        k.want.yaw = k.keep.yaw + turn;
        // 0x2235A0: a wall within 4 on the way of the turn (1/6 .. 5/6 of it) turns it the other way
        let o = mid(false);
        let blocked = (1..6).any(|i| {
            let t = i as f32 / 6.0;
            let y = (k.keep.yaw as f32 + turn as f32 * t) as i32;
            let (x, z) = ((m[0] - o[0]) * t + o[0] + sin16(y) * 4.0, (m[2] - o[2]) * t + o[2] + cos16(y) * 4.0);
            let w = near(g, x, z);
            wall(w.kind) && w.dist < 0.0
        });
        if blocked {
            turn += if turn < 0 { 0x10000 } else { -0x10000 };
            k.want.yaw = k.keep.yaw + turn;
        }
        if turn.abs() < 0x2000 {
            let o = mid(true);
            let side = |t: i32| near(g, o[0] + dist * sin16(t), o[2] + dist * cos16(t)).dist;
            let y = k.want.yaw;
            k.keep.yaw = if side(y - 0x2000) <= side(y + 0x2000) { y + 0x2000 } else { y - 0x2000 };
        }
    }
    let k = &mut f.cam;
    let o = mid(false);
    (k.cur.target[0], k.cur.target[2]) = (o[0], o[2]);
    let h = g.height(o[0], o[2]);
    let mut y = (f.sides[0].sk.joints[0][1] + f.sides[1].sk.joints[0][1]) * 0.5 + f32::from_bits(0x3E4C_CCCD);
    if h + f32::from_bits(0x3F4C_CCCD) < y {
        y = h + f32::from_bits(0x3F6C_CCCD);
    }
    k.cur.target[1] += (y - k.cur.target[1]) * 0.25;
    k.x744 = if k.x744 > 0 { k.x744 } else { 1 };
    let t = doa2::vmath::div(k.x740.wrapping_mul(k.x740) as f32, k.x744.wrapping_mul(k.x744) as f32).clamp(0.0, 1.0);
    k.cur.pitch = if t < 0.25 {
        k.keep.pitch = ((k.keep.pitch - 0x8000) & 0xFFFF) - 0x8000;
        (k.keep.pitch as f32 * t * 4.0) as i32
    } else {
        k.keep.pitch
    };
    let u = 1.0 - t;
    k.cur.yaw = (k.keep.yaw as f32 + u * k.want.yaw.wrapping_sub(k.keep.yaw) as f32) as i32;
    let d = distance(g, pos, 0, k.x7c0, k.cur.fov);
    let d = if d < k.keep.dist { k.keep.dist } else { d } * 0.5;
    k.cur.dist = d + d * u;
    k.x740 -= 1;
    if k.x740 <= 0 {
        (k.x740, k.x7cf) = (0, 0);
        k.request(1, None);
    }
    if k.x7c6 as i16 >= 5 {
        k.request(1, None);
        k.x7cf = 1;
    }
    k.cur.dist = k.cur.dist.clamp(2.5, 12.0);
}

/// 0x21DAA8: character `chr`'s record for action `action` in its list [0x440DD0 + 4 chr] (0x30 bytes, ended by
/// 0xFFFF), 0 for none.
fn record(d: &Data, chr: u8, action: u16) -> u32 {
    if chr >= 0x19 || action > 0xFFFE {
        return 0;
    }
    let l = d.u32(0x440DD0 + 4 * u32::from(chr));
    (l..).step_by(0x30).take(4096).map(|a| (a, d.u32(a))).take_while(|&(_, v)| v != 0xFFFF).find(|&(_, v)| v == u32::from(action)).map_or(0, |(a, _)| a)
}

/// 0x227A18 (mode 3): a program (+0x72C, ops by 0x446418) moving the tracks (0x229058) in the stage's or a fighter's
/// space; at its end the mode +0x730.
fn program_mode(f: &mut Fight, c: &Common, g: &Ground) {
    let k = &mut f.cam;
    if k.x7cc != 0 {
        k.init();
        (k.x7b2, k.x7ca, k.x7c9, k.x7d0, k.x7d1, k.x7d2) = (1, 1, 1, 1, 1, 1);
        (k.x7ce, k.x7cf, k.x7b0, k.x7b1, k.x7b3) = (0, 0, 0, 0, 0);
        (k.x735, k.x724, k.x728, k.x730) = (k.x7db, -1, 1, 1);
        for t in &mut k.tracks {
            (t.pc, t.x8c, t.wait, t.kind, t.last) = (0, 0, -1, 0, 0);
        }
        for s in &mut k.scalars {
            (s.pc, s.x50, s.wait, s.kind) = (0, 0, -1, 0);
        }
    }
    matrices(f);
    let d = &c.camera;
    let mut wait = f.cam.x724;
    if f.cam.x72c != 0 && d.op(f.cam.x72c).0 < 0xF && wait <= 0 {
        for _ in 0..0x200 {
            program_op(f, c, g);
            wait = f.cam.x724;
            if f.cam.x72c == 0 || d.op(f.cam.x72c).0 >= 0xF || 0 < wait {
                break;
            }
        }
    }
    if 0 <= wait {
        tracks(f, c);
        let k = &mut f.cam;
        k.x728 -= 1;
        if k.x728 <= 0 {
            (k.x728, k.x724) = (1, k.x724 - 1);
        }
    }
    let k = &mut f.cam;
    if k.x724 < 0 {
        k.request(k.x730 as u8, None);
        if k.x7b1 != 0 {
            k.cur.eye = k.fin.eye;
        }
    }
}

/// 0x227C40: the fighters' matrices (at their positions, turned to the fighters' way [64E460] + / - a quarter), the
/// stage's kept and (+0x720) moved with the fighter +0x7DD (not with [64E452], [64EF60] and [64EF62] 0, [64E4E1] 3,
/// [64E312], [64E308] or [64E4DF] 0), then turned round +0x2A60 by +0x2A70 with +0x2A74 (a wall throw's, 0x2BA150).
fn matrices(f: &mut Fight) {
    let k = &mut f.cam;
    k.x737 = 0;
    k.stage_was = k.stage;
    for p in 0..2 {
        let mut m = Mat::IDENTITY;
        m.translate(f.sides[p].pos);
        m.rot_y(i32::from(f.e460) + if p == 0 { 0x4000 } else { 0xC000 });
        k.players[p] = m;
    }
    if k.x720 == 0 {
        return;
    }
    let s = &f.sides[usize::from(k.x7dd & 1)];
    let mut d = [0.0; 2];
    if !(f.e452 != 0 || f.ef60 != 0 && f.ef62 == 0 || f.e4e1 == 3 || f.e312 != 0 || f.e308 != 0 || f.e4df == 0) {
        d = [s.pos[0] - s.kept[0], s.pos[2] - s.kept[2]];
        // a position jump's first step takes all of it off, the others their step (0x227E30). shortcut: [4898F0] is
        // not ported
        if s.sc.x2fe3a != 0 && s.sk.shift_k == 2 {
            d = [d[0] - (s.pos[0] - s.sk.shift[0]), d[1] - (s.pos[2] - s.sk.shift[1])];
        } else if s.sc.x2fe3a != 0 {
            d = [d[0] - s.sk.shift[2], d[1] - s.sk.shift[3]];
        }
    }
    k.stage.0[3][0] += d[0];
    k.stage.0[3][2] += d[1];
    if d[0] != 0.0 || d[1] != 0.0 {
        k.x737 = 1;
    }
    if k.x2a74 != 0 {
        let c = k.x2a60;
        let mut m = Mat::IDENTITY;
        m.translate(c);
        m.rot_y(k.x2a70);
        m.translate(c.map(|v| 0.0 - v));
        (k.stage, k.x737) = (k.stage.mul(&m), 1);
    }
}

/// One op of a camera program (0x446418): 0 the stage's matrix as is, 4 at a fighter (its jump start) on the ground,
/// turned by its yaw, 5 kind 2 mirrors by the fighter, 11 on to another program, 12 a track's program, 14 a wait.
/// shortcut: the other ops are stepped over.
fn program_op(f: &mut Fight, c: &Common, g: &Ground) {
    let d = &c.camera;
    let pc = f.cam.x72c;
    let (op, next) = d.op(pc);
    let k = &mut f.cam;
    k.x72c = next;
    match op {
        0 => {
            k.stage = Mat::IDENTITY;
            (k.tracks[0].mat, k.tracks[1].mat) = (0x620, 0x620);
            (k.x7b1, k.x7b3, k.x720, k.x734, k.x735) = (0, 0, 0, 0, k.x7db);
        }
        4 => {
            // 0x228290: the stage's matrix at a fighter (0 / 1 by number, 2.. by +0x7DD: 2 / 4 / 6.. it, 3 / 5 the
            // other) on the ground, turned by the fighters' way (kinds 0..3) or its own (6..)
            let fcb = f.sides[0].sc.fcb0 != 0 || f.sides[1].sc.fcb0 != 0;
            let arg = d.u32(pc + 4) as i32;
            let me = k.x7dd != 0;
            let (p, kind) = match arg {
                ..2 => (arg as usize, 0),
                2 => (usize::from(me), 0),
                3 => (usize::from(!me), 0),
                4 => (usize::from(me), 1),
                5 => (usize::from(!me), 1),
                _ => (usize::from(me), 2),
            };
            let at = |s: &doa2::commands::Side| if s.sc.x2fe3a != 0 && !fcb { (s.sk.shift[0], s.sk.shift[1]) } else { (s.pos[0], s.pos[2]) };
            let (x, z) = at(&f.sides[p]);
            let y = g.height(x, z);
            let quarter = |w: i32| w.wrapping_add(if p == 0 { 0x4000 } else { 0xC000 });
            let angle = match kind {
                0 if f.sides[0].sc.x2fe3a != 0 || f.sides[1].sc.x2fe3a != 0 => {
                    // the jump starts' (or places') way
                    let pt = |s: &doa2::commands::Side| if s.sc.x2fe3a != 0 { (s.sk.shift[0], s.sk.shift[1]) } else { (s.pos[0], s.pos[2]) };
                    let (a, b) = (pt(&f.sides[0]), pt(&f.sides[1]));
                    quarter(i32::from(atan2(a.1 - b.1, b.0 - a.0)))
                }
                0 => quarter(i32::from(f.e460)),
                // shortcut: kind 1 (away from the nearest wall, 0x305E90 / 0x306050) is not ported
                1 => return,
                _ => (f.sides[p].b14 as i32).wrapping_add(0x4000),
            } & 0xFFFF;
            k.x7b1 = 1;
            k.x7b3 = u8::from(matches!(f.mode, 9 | 0xB | 0xD | 0xF | 0x12));
            let mut m = Mat::IDENTITY;
            m.translate([x, y, z]);
            m.rot_y(angle);
            k.stage = m;
            (k.tracks[0].mat, k.tracks[1].mat, k.x720) = (0x620, 0x620, 1);
        }
        5 => {
            // 0x228620: +0x734 (mirrored): 0 / 1, +0x7DD ^ +0x735 (2) or not (3), the fighter +0x7DD's +0x3A (4),
            // flipped (6). shortcut: kind 5 (by the walls left and right, 0x305E90 / 0x306050) is not ported
            let kind = d.u32(pc + 4);
            k.x734 = match kind {
                0 | 1 => kind as u8,
                2 => k.x7dd ^ k.x735,
                3 => u8::from(k.x7dd ^ k.x735 == 0),
                4 => f.sides[usize::from(k.x7dd & 1)].b3a as u8,
                6 => u8::from(k.x734 == 0),
                _ => k.x734,
            };
        }
        // 0x228938: +0x7CF (a cut)
        8 => k.x7cf = d.u8(pc + 4),
        11 => {
            // 0x2289D8: on to program +8 ([0x4335A4] + 4 index; < 0: the next op) when the kind's test holds: 0 the
            // fighter +0x7DD's +0x3A, 2 +0x7DD ^ +0x735, 4 that ^ the fighter's +0x3A, 5 the fighters' midpoint's
            // nearest wall (0x307CD8) away from the side the camera is on; 3 never.
            // shortcut: kind 1 (by the fighter's action record's points, 0x21DAA8 / 0x22AAF8) is not ported (never on)
            let me = &f.sides[usize::from(k.x7dd & 1)];
            let on = match d.u32(pc + 4) {
                0 => me.b3a != 0,
                2 => k.x7dd ^ k.x735 != 0,
                4 => (k.x7dd != k.x735) != (me.b3a != 0),
                5 => {
                    let (a, b) = (f.sides[0].pos, f.sides[1].pos);
                    let w = near(g, (a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5);
                    let way = u32::from(f.e460).wrapping_add(if k.x7dd != 0 { 0x8000 } else { 0 });
                    let v = w.angle.wrapping_add(0xC000).wrapping_sub(way) & 0xFFFF;
                    !(0x4001..0xC000).contains(&v) && wall(w.kind)
                }
                _ => false,
            };
            let to = d.u32(pc + 8) as i32;
            if on && to >= 0 {
                k.x72c = d.u32(d.u32(0x4335A4).wrapping_add(4 * to as u32));
            }
        }
        12 => {
            let (n, i) = (d.u32(pc + 4), d.u32(pc + 8));
            let prog = |t: u32| d.u32(d.u32(t).wrapping_add(i.wrapping_mul(4)));
            match n {
                0 | 1 => {
                    let t = &mut k.tracks[n as usize];
                    (t.x8c, t.count, t.pc, t.wait) = (0, 1, prog(if n == 0 { 0x4335AC } else { 0x4335B4 }), 0);
                }
                2 | 3 => {
                    let s = &mut k.scalars[n as usize - 2];
                    (s.x50, s.count, s.pc, s.wait) = (0, 1, prog(if n == 2 { 0x4335BC } else { 0x4335C4 }), 0);
                }
                _ => {}
            }
        }
        14 => {
            // shortcut: [64E3C8] (0x229000) is not ported
            (k.x724, k.x728) = (d.u32(pc + 4) as i32, 1);
        }
        _ => {}
    }
}

/// 0x229058: the tracks' frame: the target's and eye's points through their matrices, the roll and field of view.
fn tracks(f: &mut Fight, c: &Common) {
    for i in 0..2 {
        let k = &mut f.cam;
        k.tracks[i].out = {
            let p = if i == 0 { k.cur.target } else { k.cur.eye };
            [p[0], p[1], p[2], k.tracks[i].out[3]]
        };
        let moved = track_step(f, c, i);
        let k = &mut f.cam;
        if moved {
            // mirrored (+0x734 1): x flipped in the matrix's space
            if k.x734 == 1 {
                k.tracks[i].out[0] = 0.0 - k.tracks[i].out[0];
            }
            // shortcut: a track without a matrix (+0x50 0: none applied) is not ported
            if let Some(m) = k.mat(k.tracks[i].mat) {
                let o = k.tracks[i].out;
                let p = m.apply([o[0], o[1], o[2]], o[3]);
                let p = [p[0], p[1], p[2]];
                if i == 0 {
                    k.cur.target = p;
                } else {
                    k.cur.eye = p;
                }
            }
        } else if k.x737 != 0 {
            // 0x229144: the point carried from the stage's matrix a frame before (0x6E0, inverted by 0x379520) to the
            // stage's now (0x620)
            let p = if i == 0 { k.cur.target } else { k.cur.eye };
            let q = k.stage.point(k.stage_was.rigid_inverse().point(p));
            if i == 0 {
                k.cur.target = q;
            } else {
                k.cur.eye = q;
            }
        }
    }
    let deg = |r: f32| r * 180.0 / f32::from_bits(0x4049_0FDB);
    let rad = |d: f32| d * f32::from_bits(0x4049_0FDB) / 180.0;
    let k = &mut f.cam;
    (k.scalars[0].cur, k.scalars[0].prev) = (deg(k.cur.roll), deg(k.was[1].roll));
    k.scalars[0].val = k.scalars[0].cur;
    if scalar_step(&mut f.cam.scalars[0], c) {
        let k = &mut f.cam;
        if k.x734 == 1 {
            k.scalars[0].val = 0.0 - k.scalars[0].val;
        }
        k.scalars[0].cur = k.scalars[0].val;
        k.cur.roll = rad(k.scalars[0].cur);
    }
    let k = &mut f.cam;
    (k.scalars[1].cur, k.scalars[1].prev) = (deg(k.cur.fov), deg(k.was[1].fov));
    k.scalars[1].val = k.scalars[1].cur;
    scalar_step(&mut f.cam.scalars[1], c);
    let k = &mut f.cam;
    k.scalars[1].cur = k.scalars[1].val;
    k.cur.fov = rad(k.scalars[1].val);
}

/// The frame counters a track and a value track share (0x229650.. / 0x22A274..; [64EE00] 0: one sub-frame): the
/// wait counted down, then the frame stepped; true past the last frame (the kind ends).
fn counters(wait: &mut i32, count: &mut i32, total: i32, step: &mut i32, sub: &mut i32) -> bool {
    if 0 < *wait {
        *count -= 1;
        if *count <= 0 {
            (*wait, *count) = (*wait - 1, 1);
        }
    }
    if total < *step {
        return true;
    }
    *sub += 1;
    if 1 <= *sub {
        (*sub, *step) = (0, *step + 1);
    }
    total < *step || (!(*step < total) && 0 < *sub)
}

/// 0x229428: a point track's frame: its program's ops (0x446458: 5 an eased move, 8 a wait), then kind 2 the point
/// eased from start to end (0x22A640 / 0x22A748). True when the point moved.
fn track_step(f: &mut Fight, c: &Common, i: usize) -> bool {
    let d = &c.camera;
    for _ in 0..0x200 {
        let t = f.cam.tracks[i];
        if t.pc == 0 || d.op(t.pc).0 >= 9 || 0 < t.wait {
            break;
        }
        track_op(f, c, i);
    }
    let k = &mut f.cam;
    let t = &mut k.tracks[i];
    // shortcut: kind 5 (0x2295C8) is not ported
    let moved = matches!(t.kind, 1..=4);
    if moved {
        let s = eased(t.step, t.total, t.ease, t.sub);
        for j in 0..3 {
            t.out[j] = match t.kind {
                1 => t.start[j],
                2 => t.start[j] + (t.end[j] - t.start[j]) * s,
                4 => bezier([t.start[j], t.mid[0][j], t.mid[1][j], t.end[j]], s),
                _ => lagrange([t.start[j], t.mid[0][j], t.mid[1][j], t.end[j]], f32::from_bits(0x3EAA_AAAB), f32::from_bits(0x3F2A_AAAB), s),
            };
        }
        t.out[3] = 1.0;
    }
    let (total, mut step, mut sub) = (t.total, t.step, t.sub);
    if counters(&mut t.wait, &mut t.count, total, &mut step, &mut sub) {
        (t.last, t.kind) = (t.kind, 0);
    }
    (t.step, t.sub) = (step, sub);
    moved
}

/// 0x21F8A8: the value at `t` of the cubic Bezier curve over `p`.
fn bezier(p: [f32; 4], t: f32) -> f32 {
    let (t2, t3x) = (t * t, t * 3.0);
    let t3 = t * t2;
    let (b, c) = (t3 * 3.0, t2 * 3.0);
    let k0 = ((0.0 - t3 + c) - t3x) + 1.0;
    let k1 = (b - t2 * 6.0) + t3x;
    let k2 = 0.0 - b + c;
    ((p[0] * k0 + p[1] * k1) + p[2] * k2) + p[3] * t3
}

/// 0x21F4F8: the value at `t` of the polynomial through `y` at 0, `x1`, `x2` and 1 (Lagrange's form).
fn lagrange(y: [f32; 4], x1: f32, x2: f32, t: f32) -> f32 {
    let x = [0.0, x1, x2, 1.0];
    let mut sum = 0.0;
    for i in 0..4 {
        let (mut num, mut den) = (1.0f32, 1.0f32);
        for j in (0..4).filter(|&j| j != i) {
            num *= t - x[j];
            den *= x[i] - x[j];
        }
        num *= y[i];
        if den != 0.0 {
            sum += num / den;
        }
    }
    sum
}

/// A point track's op (0x446458): 1 a point, 2 an eased move, 3 a curve through four points, 5 an eased move to a point from where it is now, 6 a Bezier curve on from it, 8 a wait. shortcut: the others are
/// stepped over; [64E3C8], [64E54D] 9.., [64FCB0] are not ported.
fn track_op(f: &mut Fight, c: &Common, i: usize) {
    let d = &c.camera;
    let k = &mut f.cam;
    let pc = k.tracks[i].pc;
    let (op, next) = d.op(pc);
    let p = |o: u32| [d.f32(pc + o), d.f32(pc + o + 4), d.f32(pc + o + 8), 1.0];
    match op {
        1 => (k.tracks[i].kind, k.tracks[i].start, k.tracks[i].total, k.tracks[i].step, k.tracks[i].sub) = (1, p(4), 0, 0, 0),
        2 | 3 => {
            let t = &mut k.tracks[i];
            (t.kind, t.total, t.step, t.sub, t.ease, t.start) = (i32::from(op), d.u32(pc + 4) as i32, 0, 0, d.u32(pc + 8) as i32, p(0xC));
            if op == 2 {
                t.end = p(0x18);
            } else {
                (t.mid, t.end) = ([p(0x18), p(0x24)], p(0x30));
            }
        }
        5 => {
            let at = if i == 0 { k.cur.target } else { k.cur.eye };
            let (m, mirrored) = (k.mat(k.tracks[i].mat), k.x734 == 1);
            let t = &mut k.tracks[i];
            (t.kind, t.total, t.step, t.sub, t.ease) = (2, (d.u32(pc + 4) as i32).wrapping_add(1), 1, 0, d.u32(pc + 8) as i32);
            // 0x229B88: the point now in the matrix's space (none: as it is), x flipped when mirrored (+0x734 1)
            let s = m.map_or([at[0], at[1], at[2], 1.0], |m| inverse(&m).apply(at, 1.0));
            t.start = [s[0], s[1], s[2], 1.0];
            if mirrored {
                t.start[0] = 0.0 - t.start[0];
            }
            t.end = [d.f32(pc + 0xC), d.f32(pc + 0x10), d.f32(pc + 0x14), 1.0];
            // 0x229C58: after a wall correction, cut to a nearby target
            // rather than interpolate through the old throw position.
            let skip = matches!(f.mode, 9 | 0xB | 0xD | 0xF | 0x12) && f.sides.iter().any(|s| s.fc00 != 0);
            if !skip && f.sides.iter().any(|s| s.sc.fcb0 != 0) && (t.start[1] - t.end[1]).abs() <= 2.0 {
                t.start = t.end;
            }
        }
        6 => {
            // 0x229D68: a curve on from the point now (+0x64) along its last move (from +0x68: the view before)
            let (at, was) = if i == 0 { (k.cur.target, k.was[1].target) } else { (k.cur.eye, k.was[1].eye) };
            let (m, mirrored) = (k.mat(k.tracks[i].mat), k.x734 == 1);
            let n = (d.u32(pc + 4) as i32).wrapping_add(1);
            let (mid1, end) = (p(0xC), p(0x18));
            let scale = f32::from_bits(0x461C_4000); // [64AE28]
            let mut start = [at[0], at[1], at[2], 1.0];
            let mut mid0 = [(at[0] - was[0]) * scale, (at[1] - was[1]) * scale, (at[2] - was[2]) * scale, 1.0];
            // 0x28D760 (the VU's ACC sums) and 0x3796B8 (rounded at each add)
            let v: [f32; 3] = std::array::from_fn(|j| mid1[j] - end[j]);
            let dist = madd(madd(v[0] * v[0], v[1], v[1]), v[2], v[2]).abs().sqrt();
            if ((mid0[0] * mid0[0] + mid0[1] * mid0[1]) + mid0[2] * mid0[2]).sqrt() != 0.0 {
                mid0 = doa2::chains::resize(mid0, dist);
            }
            mid0 = [mid0[0] + at[0], mid0[1] + at[1], mid0[2] + at[2], mid0[3]];
            if let Some(m) = m {
                let inv = inverse(&m);
                (start, mid0) = (inv.apply([start[0], start[1], start[2]], start[3]), inv.apply([mid0[0], mid0[1], mid0[2]], mid0[3]));
            }
            if mirrored {
                (start[0], mid0[0]) = (0.0 - start[0], 0.0 - mid0[0]);
            }
            let t = &mut k.tracks[i];
            (t.kind, t.total, t.step, t.sub, t.ease) = (4, if f.e3c8 != 0 { n.wrapping_mul(5).wrapping_add(3) / 6 } else { n }, 1, 0, d.u32(pc + 8) as i32);
            (t.start, t.mid, t.end) = (start, [mid0, mid1], end);
        }
        8 => (k.tracks[i].wait, k.tracks[i].count) = (d.u32(pc + 4) as i32, 1),
        _ => {}
    }
    k.tracks[i].pc = next;
}

/// 0x22A140: a value track's frame: its program's ops (0x446480: 1 a value, 8 a wait), kind 1 the value set. True
/// when it was.
fn scalar_step(s: &mut Scalar, c: &Common) -> bool {
    let d = &c.camera;
    for _ in 0..0x200 {
        if s.pc == 0 || d.op(s.pc).0 >= 9 || 0 < s.wait {
            break;
        }
        let (op, next) = d.op(s.pc);
        match op {
            1 => (s.kind, s.x3c, s.src, s.x40, s.x44) = (1, 0, s.pc.wrapping_add(4), 0, 0),
            8 => (s.wait, s.count) = (d.u32(s.pc + 4) as i32, 1),
            // shortcut: the other ops are stepped over
            _ => {}
        }
        s.pc = next;
    }
    // shortcut: kinds 2.. (0x22A1E0) are not ported
    let set = s.kind == 1;
    if set {
        s.val = d.f32(s.src);
    }
    let (total, mut step, mut sub) = (s.x3c, s.x40, s.x44);
    if counters(&mut s.wait, &mut s.count, total, &mut step, &mut sub) {
        s.kind = 0;
    }
    (s.x40, s.x44) = (step, sub);
    set
}

/// 0x22A640: the share of an eased move at frame `step` of `total` (sub-frames 1): 0 even, 1 squared, 2 its mirror.
fn eased(step: i32, total: i32, ease: i32, sub: i32) -> f32 {
    let total = if 0 < total { total } else { 1 };
    let (step, sub) = (step.clamp(0, total), sub.clamp(0, 1));
    let t = (sub as f32 + step as f32) / total as f32;
    match ease {
        0 => t,
        1 => t * t,
        2 => 1.0 - (1.0 - t) * (1.0 - t),
        _ => 1.0,
    }
}

/// 0x379520: a rigid matrix's inverse (the rotation transposed, the origin turned back).
fn inverse(m: &Mat) -> Mat {
    let r = m.0;
    let mut n = Mat([[r[0][0], r[1][0], r[2][0], 0.0], [r[0][1], r[1][1], r[2][1], 0.0], [r[0][2], r[1][2], r[2][2], 0.0], r[3]]);
    let t = r[3];
    let v: [f32; 3] = std::array::from_fn(|j| madd(madd(n.0[0][j] * t[0], n.0[1][j], t[1]), n.0[2][j], t[2]));
    n.0[3] = [0.0 - v[0], 0.0 - v[1], 0.0 - v[2], t[3]];
    n
}

/// 0x21EBE0: the point 10 away from winner `w` (at the foe's height) that its win pose `pose` faces: per character
/// (0x442B88) its pose's (0xA7.. / 0xD2.. as 0..) view records, the first whose three points (its +0x10 away at
/// its +4 way, +0x24 at +0x18, half their sum between) are clear of walls within 0.5 (0x307CD8; no wall kind 8.. by
/// the first: clear) at the fighters' way [64E460] (+0x8000 for player 1) turned by 0..0xFFFF in 0xE38 steps
/// ([x2a84] its index), else the way 5 off with the farthest wall from +0x14 on (0xFF). None (0xFF): no records.
pub fn win_eye(f: &mut Fight, c: &Common, g: &Ground, w: usize, pose: u16) -> Option<[f32; 3]> {
    let d = &c.camera;
    f.cam.x2a84 = 0xFF;
    let (me, foe) = (&f.sides[w], &f.sides[w ^ 1]);
    let base = u32::from(f.e460).wrapping_add(if w != 0 { 0x8000 } else { 0 });
    let i = i32::from(pose) - if pose < 0xD2 { 0xA7 } else { 0xCD };
    let poses = d.win_views.get(usize::from(me.chr))?;
    let list = poses.get(usize::try_from(i).ok()?).filter(|l| !l.is_empty())?;
    let at = |a: u32, r: f32| [me.pos[0] + r * cos16(a as i32), me.pos[2] - r * sin16(a as i32)];
    let clear = |q: [f32; 2]| near(g, q[0], q[1]).dist >= 0.5;
    for (k, &r) in list.iter().enumerate() {
        let (a0, a1) = (d.u32(r + 4).wrapping_add(base), d.u32(r + 0x18).wrapping_add(base));
        let mid = ((a1.wrapping_sub(a0).wrapping_add(0x8000) & 0xFFFF) as i32 - 0x8000) / 2;
        let mid = (mid as u32).wrapping_add(a0);
        let (r0, r1) = (d.f32(r + 0x10), d.f32(r + 0x24));
        let mut by = 0u32;
        while by <= 0xFFFF {
            let first = at(a0.wrapping_add(by), r0);
            let found = near(g, first[0], first[1]).kind < 8 || clear(first) && clear(at(a1.wrapping_add(by), r1)) && clear(at(mid.wrapping_add(by), (r0 + r1) * 0.5));
            if found {
                f.cam.x2a84 = k as u8;
                let a = base.wrapping_add(by);
                return Some([me.pos[0] + 10.0 * cos16(a as i32), foe.pos[1], me.pos[2] - 10.0 * sin16(a as i32)]);
            }
            by += 0xE38;
        }
    }
    // none clear: the way with the farthest wall, 5 off from +0x14 + the first record's +0x18
    let r = list[0];
    let mut best = (0.0, me.b14);
    let mut by = 0u32;
    while by <= 0xFFFF {
        let q = at(me.b14.wrapping_add(by).wrapping_add(d.u32(r + 0x18)), 5.0);
        let dist = near(g, q[0], q[1]).dist;
        if best.0 < dist {
            best = (dist, me.b14.wrapping_add(by));
        }
        by += 0xE38;
    }
    Some([me.pos[0] + 10.0 * cos16(best.1 as i32), foe.pos[1], me.pos[2] - 10.0 * sin16(best.1 as i32)])
}

/// 0x224F40 (mode 11, a win pose's view; [x7dd] the winner): the target over the winner (bone 1's y - 0.05); at the
/// start the easing set (24 / 16 frames 0, [x12C] 0.01), the winner's +0x14, character, costume, pose (0xA7.. /
/// 0xD2.. as 0..; 0 past its views) and +0x3A kept, the record [x76C] (0 past them); each frame the view's pitch, yaw
/// (from the kept +0x14 + 0x4000; mirrored by +0x3A), roll, field of view (degrees) and distance from the record's
/// start (+0, +4, +8, +0xC, +0x10) to its end (+0x14..) over its frames +0x28 (5/6 with [64E3C8]), eased out
/// (1 - (10 (1 - t))^2 / 100); the wanted view the same at the start.
fn win_mode(f: &mut Fight, c: &Common) {
    let d = &c.camera;
    let s = f.sides[usize::from(f.cam.x7dd).min(1)];
    let k = &mut f.cam;
    k.x7cf = 0;
    k.want.target = [s.pos[0], s.sk.joints_was[1][0][1] - 0.05, s.pos[2]];
    if k.x7cc != 0 {
        k.init();
        (k.x7b2, k.x7ce, k.x7cf, k.x7b0, k.x7b1, k.x7b3) = (1, 1, 1, 0, 1, 0);
        (k.x12c, k.x128, k.x130) = (0.01, 0.0, 0.0);
        (k.x100, k.x104, k.x108) = (0, 0, 0);
        (k.xf0, k.xf4, k.xf8, k.x10c, k.x110, k.x114) = (16.0, 16.0, 16.0, 0.0, 0.0, 0.0);
        (k.x770, k.x768, k.x772, k.x764, k.x776) = (s.chr.into(), 0, s.b2.into(), s.b14, s.b3a.into());
        let pose = s.action.wrapping_sub(if s.action < 0xD2 { 0xA7 } else { 0xCD }) as i16;
        let poses = d.win_views.get(usize::from(s.chr)).map_or(0, Vec::len);
        k.x774 = if (pose as i32) < poses as i32 && pose >= 0 { pose } else { 0 };
        let views = d.win_views.get(usize::from(s.chr)).and_then(|l| l.get(k.x774 as usize)).map_or(0, Vec::len);
        if k.x76c >= views as i32 {
            k.x76c = 0;
        }
    }
    k.x768 += 1;
    let n = k.x768;
    let Some(&r) = d.win_views.get(usize::from(k.x770)).and_then(|l| l.get(k.x774.max(0) as usize)).and_then(|l| l.get(k.x76c.max(0) as usize)) else {
        return;
    };
    let i = |o: u32| d.u32(r + o) as i32;
    let mut frames = i(0x28);
    if f.e3c8 != 0 {
        frames = (frames * 5 + 3) / 6;
    }
    let t = (if frames < n { frames } else { n }) as f32 / frames as f32;
    let e = (1.0 - t) * 10.0;
    let e = (100.0 - e * e) / 100.0;
    let turn = |a: i32, b: i32| ((b.wrapping_sub(a).wrapping_add(0x8000) & 0xFFFF) - 0x8000) as f32 * e;
    let lerp = |a: u32, b: u32| (d.f32(r + b) - d.f32(r + a)) * e + d.f32(r + a);
    k.cur.pitch = (turn(i(0), i(0x14)) as i32).wrapping_add(i(0));
    let mut roll = lerp(8, 0x1C);
    let mut yaw = (turn(i(4), i(0x18)) as i32).wrapping_add(i(4));
    if k.x776 != 0 {
        yaw = yaw.wrapping_neg();
        roll = 0.0 - roll;
    }
    k.cur.yaw = yaw.wrapping_add(k.x764 as i32).wrapping_add(0x4000);
    k.cur.roll = roll * std::f32::consts::PI / 180.0;
    k.cur.fov = lerp(0xC, 0x20) * std::f32::consts::PI / 180.0;
    k.cur.dist = lerp(0x10, 0x24);
    if k.x7cc != 0 {
        (k.want.dist, k.want.pitch, k.want.roll, k.want.yaw, k.want.fov) = (k.cur.dist, k.cur.pitch, k.cur.roll, k.cur.yaw, k.cur.fov);
    }
}
