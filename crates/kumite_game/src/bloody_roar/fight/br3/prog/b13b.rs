//! The PS2 game's code at 0x13b000..0x13f000, ported (engine addition): see `prog` for the conventions. The
//! fighters' push apart, the hit checks against the stage and the other fighter, the beast gauge and the health's
//! recovery, the debug collision display, the pad history and the command (move input) matcher.
//!
//! Functions here that hand the address of a stack buffer to another function keep that buffer in the game's RAM, on
//! a stack of this file's own (`frame_enter` / `frame_leave`) near the top of RAM, where the program's own stack is.
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::collapsible_match, clippy::needless_return, clippy::needless_late_init)]

use super::super::ram::Ram;
use super::super::Machine;

/// The word holding the stack pointer of the stack buffers (0: not used yet, the stack starts at `STACK_TOP`).
const STACK_PTR: u32 = 0x01ff_fff0;
/// The top of the stack buffers (the program's stack is the last MiB of RAM).
const STACK_TOP: u32 = 0x01ff_f000;

/// A stack frame of `n` bytes (16-byte aligned): its address.
fn frame_enter(ram: &mut Ram, n: u32) -> u32 {
    let mut sp = ram.r32(STACK_PTR);
    if sp == 0 {
        sp = STACK_TOP;
    }
    sp = (sp - n) & !0xf;
    ram.w32(STACK_PTR, sp);
    sp
}

/// The stack frame at `sp` given back.
fn frame_leave(ram: &mut Ram, sp: u32, n: u32) {
    ram.w32(STACK_PTR, sp + n);
}

/// VU0's x*x + y*y + z*z (VMUL.xyz, VADDy.x, VADDz.x).
fn vsq(v: [f32; 4]) -> f32 {
    let x = v[0] * v[0] + v[1] * v[1];
    x + v[2] * v[2]
}

/// VU0's division (VDIV): the largest float of the right sign for a division by zero.
fn vu_div(a: f32, b: f32) -> f32 {
    if b == 0.0 {
        if a.is_sign_negative() ^ b.is_sign_negative() {
            -f32::MAX
        } else {
            f32::MAX
        }
    } else {
        a / b
    }
}

/// The program's VU0 normalize: xyz over their length, w 0.
fn vnorm(v: [f32; 4]) -> [f32; 4] {
    let q = vu_div(1.0, vsq(v).sqrt());
    [v[0] * q, v[1] * q, v[2] * q, 0.0]
}

fn vadd(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

fn vsub(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

fn vscale(a: [f32; 4], k: f32) -> [f32; 4] {
    [a[0] * k, a[1] * k, a[2] * k, a[3] * k]
}

/// x / 16 rounded toward zero times 16 taken from x (the program's signed `x % 16`).
fn rem16(x: i32) -> i32 {
    x.wrapping_rem(16)
}

/// The hit-collision scratch (the program's 0x1f4070 block): the found contact vector and the hit effect request.
const HIT_VEC: u32 = 0x001f_4070;
/// The collision query's result record (`f_126fd8` / `f_12698c`).
const HIT_QUERY: u32 = 0x001f_50a8;

#[allow(unused_variables, clippy::too_many_arguments)]
impl Machine {
    /// 0x13bb94: the fighter's attack collision set (+0x150) reset (mode 2).
    pub(crate) fn f_13bb94(&mut self, a0: u32) {
        let set = self.ram.r32(a0 + 0x150);
        self.f_125e60(set, 2);
    }

    /// 0x13bbb4: the fighter's attack state reset: no attack (+0x144 -1), damage 0, hit counters 0, the body and
    /// guard sets (+0x154, +0x158) cleared unless flag 4, the time stamp (+0x15c), the attack set reset.
    pub(crate) fn f_13bbb4(&mut self, a0: u32) {
        self.ram.wi32(a0 + 0x144, -1);
        self.ram.w32(a0 + 0x148, 0);
        self.ram.w16(a0 + 0x14c, 0);
        self.ram.w16(a0 + 0x14e, 0);
        if self.ram.r32(a0) & 4 == 0 {
            self.ram.w32(a0 + 0x154, 0);
            self.ram.w32(a0 + 0x158, 0);
        }
        let t = self.f_145984();
        self.ram.wf32(a0 + 0x15c, t);
        self.f_13bb94(a0);
    }

    /// 0x13bc14: nothing.
    pub(crate) fn f_13bc14(&mut self) {}

    /// 0x13bc1c: the two fighters' attacks against each other: each one's hit test (0x13a130), the hit's data
    /// (0x139fc0, 0x13a044, 0x13a8a4), the stronger hit kept when both hit (damage x attack scale / 128), the hits
    /// applied (0x13aab4), then the guard / clash flags of +0x12c settled.
    pub(crate) fn f_13bc1c(&mut self, a0: u32) {
        let s0 = self.ram.r32(a0 + 0x24);
        self.attacks_between(a0, s0, true);
    }

    /// 0x13bc1c's body for the fighters `s1` and `s0` (engine: the 4-fighter fights run it for every pair of
    /// enemies, `move_spheres` false there as each fighter's attack spheres (0x13a5f4) are moved once a frame).
    pub(crate) fn attacks_between(&mut self, s1: u32, s0: u32, move_spheres: bool) {
        let or = |m: &mut Machine, a: u32, v: u32| {
            let x = m.ram.r32(a);
            m.ram.w32(a, x | v);
        };
        let and = |m: &mut Machine, a: u32, v: u32| {
            let x = m.ram.r32(a);
            m.ram.w32(a, x & v);
        };
        if self.ram.r32(s1 + 0x128) & 0x1000_0000 != 0 {
            or(self, s1 + 0x12c, 0x4000_0000);
        }
        if self.ram.r32(s0 + 0x128) & 0x1000_0000 != 0 {
            or(self, s0 + 0x12c, 0x4000_0000);
        }
        if self.ram.r32(s1 + 0x128) & 0x80_0000 != 0 {
            or(self, s1 + 0x12c, 0x2000);
        }
        if self.ram.r32(s0 + 0x128) & 0x80_0000 != 0 {
            or(self, s0 + 0x12c, 0x2000);
        }
        if move_spheres {
            self.f_13a5f4(s1);
            self.f_13a5f4(s0);
        }
        let mut s3 = self.f_13a130(s1, s0);
        let mut s2 = self.f_13a130(s0, s1);
        let sp = frame_enter(&mut self.ram, 0xc0);
        let (mut s4, mut s5, mut s6, mut s7) = (0i32, 0i32, 0u32, 0u32);
        let scale = |d: u32, k: u32| -> i32 {
            let x = (d as i32).wrapping_mul(k as i32);
            (if x < 0 { x.wrapping_add(0x7f) } else { x }) >> 7
        };
        if s3 != 0 {
            let v = self.f_139fc0(s1, s0);
            self.ram.w32(s0 + 0x138, v);
            s6 = self.f_13a044(s1, s0);
            s4 = scale(s6, self.ram.r32(s1 + 0x280));
            s3 = self.f_13a8a4(s1, s0, sp + 0x10);
        }
        if s2 != 0 {
            let v = self.f_139fc0(s0, s1);
            self.ram.w32(s1 + 0x138, v);
            s7 = self.f_13a044(s0, s1);
            s5 = scale(s7, self.ram.r32(s0 + 0x280));
            s2 = self.f_13a8a4(s0, s1, sp + 0x20);
        }
        if s3 != 0 {
            if s2 != 0 {
                if s4 < s5 {
                    s3 = 0;
                } else if s5 < s4 {
                    s2 = 0;
                }
            }
            if s3 != 0 {
                self.f_13aab4(s1, s0, s6, s3, sp + 0x10);
            }
        }
        if s2 != 0 {
            self.f_13aab4(s0, s1, s7, s2, sp + 0x20);
        }
        frame_leave(&mut self.ram, sp, 0xc0);
        const M1: u64 = 0x0400_0000_0004_8000;
        const M2: u64 = 0x0200_0000_1000_0000;
        if self.ram.r64(s1 + 0x128) & M1 == 0 {
            and(self, s1 + 0x12c, 0xdfff_ffff);
        }
        if self.ram.r64(s1 + 0x128) & M2 == 0 {
            and(self, s1 + 0x12c, 0xbfff_dfff);
        }
        if self.ram.r64(s0 + 0x128) & M1 == 0 {
            and(self, s0 + 0x12c, 0xdfff_ffff);
        }
        if self.ram.r64(s0 + 0x128) & M2 == 0 {
            and(self, s0 + 0x12c, 0xbfff_dfff);
        }
        if self.ram.r32(s1 + 0x12c) & 0x6000_0000 == 0 {
            self.ram.w16(s0 + 0x14c, 0);
            self.ram.w16(s0 + 0x14e, 0);
        }
        if self.ram.r32(s0 + 0x12c) & 0x6000_0000 == 0 {
            self.ram.w16(s1 + 0x14c, 0);
            self.ram.w16(s1 + 0x14e, 0);
        }
    }

    /// 0x13bf40: the fighter's guard collision set (+0x158) reset (mode 1) and its first five spheres enabled.
    pub(crate) fn f_13bf40(&mut self, a0: u32) {
        let set = self.ram.r32(a0 + 0x158);
        self.f_125e60(set, 1);
        for off in [0u32, 0x40, 0x80, 0xc0, 0x100] {
            let spheres = self.ram.r32(self.ram.r32(a0 + 0x158) + 0x3c);
            let v = self.ram.r32(spheres + off);
            self.ram.w32(spheres + off, v | 1);
        }
    }

    /// 0x13bfd0: the fighter's body spheres (+0x158) against the other's (mask 0x200 for player 0, 0x400 for player
    /// 1): on any contact both fighters get flag 0x800000 of +0x12c; the deepest contact's depth (0 none).
    pub(crate) fn f_13bfd0(&mut self, a0: u32) -> f32 {
        let s1 = a0;
        let mut f20 = 0.0f32;
        let who = self.ram.ri16(s1 + 4);
        let mut s2 = 0x200u32;
        if who != 0 {
            s2 = 0;
        }
        if who == 1 {
            s2 = 0x400;
        }
        let mut s0 = 0u32;
        while (s0 as i32) < self.ram.ri32(self.ram.r32(s1 + 0x158) + 0x34) {
            let set = self.ram.r32(s1 + 0x158);
            if self.f_126fd8(set, s0, 0x40, s2, 0x001f_5090) != 0 {
                let v = self.ram.r32(s1 + 0x12c);
                self.ram.w32(s1 + 0x12c, v | 0x80_0000);
                let o = self.ram.r32(s1 + 0x24);
                let v = self.ram.r32(o + 0x12c);
                self.ram.w32(o + 0x12c, v | 0x80_0000);
                let d = self.f_126900(0x001f_5090);
                if f20 < d {
                    f20 = d;
                }
            }
            s0 += 1;
        }
        f20
    }

    /// 0x13c0c4: the two fighters' bodies pushed apart: the hit spheres from 6 on disabled (or sphere 5 enabled
    /// when one is in a throw state), then the contact depth (0x13bfd0) shared between both by their weights
    /// (+0x81c, or 1 / 0 when flag 0x8000 of +0x12c holds one in place), each moved along the ground direction
    /// between them (0x1704c4) and placed (0x16f7f4).
    pub(crate) fn f_13c0c4(&mut self, a0: u32) {
        let s2 = a0;
        let s3 = self.ram.r32(s2 + 0x24);
        if s3 == 0 {
            return;
        }
        let v = self.ram.r32(s2 + 0x12c);
        self.ram.w32(s2 + 0x12c, v & 0xff7f_ffff);
        let v = self.ram.r32(s3 + 0x12c);
        self.ram.w32(s3 + 0x12c, v & 0xff7f_ffff);
        let a = self.ram.r32(s2 + 0x130);
        if a & 0x20_0000 != 0 {
            return;
        }
        let b = self.ram.r32(s3 + 0x130);
        if b & 0x20_0000 != 0 || a & 2 != 0 || b & 2 != 0 {
            return;
        }
        let v1 = self.ram.r32(s2 + 0x128);
        let clear = if v1 & 0x3_0000 != 0 && v1 & 0x800_0000 == 0 {
            true
        } else {
            let v1 = self.ram.r32(s3 + 0x128);
            !(v1 & 0x3_0000 == 0 || v1 & 0x800_0000 != 0)
        };
        if clear {
            for f in [s2, s3] {
                let mut i = 6i32;
                while i < self.ram.ri32(self.ram.r32(f + 0x158) + 0x34) {
                    let spheres = self.ram.r32(self.ram.r32(f + 0x158) + 0x3c);
                    let at = spheres.wrapping_add((i as u32) << 6);
                    let v = self.ram.r32(at);
                    self.ram.w32(at, v & 0xffff_fffe);
                    i += 1;
                }
            }
        } else {
            for f in [s2, s3] {
                let spheres = self.ram.r32(self.ram.r32(f + 0x158) + 0x3c);
                let v = self.ram.r32(spheres + 0x140);
                self.ram.w32(spheres + 0x140, v | 1);
            }
        }
        // f22: this fighter's share, f21: the other's, f23: their sum
        let mut f22 = 0.0f32;
        let mut f21 = 0.0f32;
        let f23;
        if self.ram.r32(s2 + 0x12c) & 0x8000 != 0 {
            f22 = 1.0;
            if self.ram.r32(s3 + 0x12c) & 0x8000 != 0 {
                f21 = 1.0;
            }
            f23 = f21 + f22;
        } else if self.ram.r32(s3 + 0x12c) & 0x8000 != 0 {
            f21 = 1.0;
            f23 = f21 + f22;
        } else {
            f22 = self.ram.ri32(s2 + 0x81c) as f32;
            f21 = self.ram.ri32(s3 + 0x81c) as f32;
            f23 = f21 + f22;
        }
        let f20 = self.f_13bfd0(s2);
        if f20 == 0.0 {
            return;
        }
        let sp = frame_enter(&mut self.ram, 0xa0);
        let mut d = vsub(self.ram.rv4(s2 + 0x180), self.ram.rv4(s3 + 0x180));
        d[1] = 0.0;
        let dir = vnorm(d);
        self.ram.wv4(sp, dir);
        let k1 = ((f20 as f64) * ((f21 / f23) as f64)) as f32;
        self.ram.wv4(sp + 0x10, vscale(dir, k1));
        let k2 = ((-f20 as f64) * ((f22 / f23) as f64)) as f32;
        self.ram.wv4(sp + 0x20, vscale(dir, k2));
        let m = self.ram.r32(s2 + 0x110);
        self.f_1704c4(m, sp + 0x10);
        let m = self.ram.r32(s3 + 0x110);
        self.f_1704c4(m, sp + 0x20);
        frame_leave(&mut self.ram, sp, 0xa0);
        let m = self.ram.r32(s2 + 0x110);
        self.f_16f7f4(m);
        let m = self.ram.r32(s3 + 0x110);
        self.f_16f7f4(m);
    }

    /// 0x13c43c: the fighter against the stage's walls and floor: the wall test (sphere 4: flag 2 of +0x13c), the
    /// floor test (sphere 0: the landing effect, or flag 4 of +0x13c when off the floor), the deepest wall contact
    /// of the spheres 0..3 (1..3 unless flags 0x11 of +0x128) added to the push vector a1, the contact normal
    /// (+0x170) and point (+0x160) kept, flag 0x1000000 of +0x12c when moving into the wall hard enough. 1 when
    /// pushed (0 when nothing touched, or off the floor after a beast knock-down).
    pub(crate) fn f_13c43c(&mut self, a0: u32, a1: u32) -> u32 {
        let s0 = a0;
        let s6 = a1;
        let mut fp = false;
        if s0 == 0 {
            return 0;
        }
        let v1 = self.ram.r32(s0 + 0x128);
        if v1 & 0x10_0000 == 0 {
            if v1 & 0x8000 != 0 {
                fp = true;
            } else {
                if (v1 as i32) < 0 && self.ram.r32(s0 + 0x134) & 0x1000 != 0 && self.ram.r32(self.ram.r32(s0 + 0x24)) & 0x20 != 0 {
                    fp = true;
                } else {
                    if self.ram.r32(s0 + 0x130) & 0x2000_0000 != 0 {
                        return 0;
                    }
                    if self.ram.r32(s0 + 0x12c) & 0x8_0000 != 0 {
                        return 0;
                    }
                }
            }
        }
        let spheres = self.ram.r32(self.ram.r32(s0 + 0x158) + 0x3c);
        let v = self.ram.r32(spheres + 0x100);
        self.ram.w32(spheres + 0x100, v & 0xffff_fffe);
        let set = self.ram.r32(s0 + 0x158);
        if self.f_126fd8(set, 4, 2, 0, HIT_QUERY) != 0 {
            self.f_12698c(HIT_QUERY);
            if !(self.ram.rf32(HIT_VEC) == 0.0 && self.ram.rf32(HIT_VEC + 8) == 0.0) {
                let v = self.ram.r32(s0 + 0x13c);
                self.ram.w32(s0 + 0x13c, v | 2);
            }
        }
        let spheres = self.ram.r32(self.ram.r32(s0 + 0x158) + 0x3c);
        let v = self.ram.r32(spheres);
        self.ram.w32(spheres, v & 0xffff_fffe);
        let set = self.ram.r32(s0 + 0x158);
        if self.f_126fd8(set, 0, 0x1000, 0, HIT_QUERY) == 0 {
            let v = self.ram.r32(s0 + 0x13c);
            self.ram.w32(s0 + 0x13c, v | 4);
        } else {
            let effect;
            if self.ram.r32(s0 + 0x128) & 0x400_0000 != 0 {
                if self.ram.r32(s0) & 0x4010 == 0x4010 {
                    self.ram.w32(HIT_VEC + 0x1b8, 1);
                    self.ram.w32(HIT_VEC + 0x1bc, 1000);
                    self.ram.w32(HIT_VEC + 0x1c0, 3);
                    effect = true;
                } else {
                    self.ram.w32(HIT_VEC + 0x1b8, 1);
                    let q = self.ram.ri32(s0 + 0x81c).wrapping_div(10);
                    self.ram.wi32(HIT_VEC + 0x1bc, q);
                    self.ram.w32(HIT_VEC + 0x1c0, 2);
                    effect = q != 0;
                }
            } else {
                let len = vsq(self.ram.rv4(s0 + 0x200)).sqrt();
                self.ram.w32(HIT_VEC + 0x1b8, 1);
                let f = self.ram.ri32(s0 + 0x81c) as f32 * len;
                let f = f * self.ram.rf32(0x0020_bfb0);
                let n = f as i32;
                self.ram.wi32(HIT_VEC + 0x1bc, n);
                self.ram.w32(HIT_VEC + 0x1c0, 0);
                effect = n != 0;
            }
            if effect {
                self.f_124d2c(0x200);
            }
        }
        // the deepest wall contact (the program's sp+0x10)
        let mut best = [0.0f32; 4];
        let mut f20 = best[0];
        let (mut s1, s4) = if self.ram.r32(s0 + 0x128) & 0x11 != 0 { (0u32, 1u32) } else { (1, 4) };
        while (s1 as i32) < s4 as i32 {
            let spheres = self.ram.r32(self.ram.r32(s0 + 0x158) + 0x3c);
            let at = spheres.wrapping_add(s1 << 6);
            let v = self.ram.r32(at);
            self.ram.w32(at, v & 0xffff_fffe);
            let set = self.ram.r32(s0 + 0x158);
            if self.f_126fd8(set, s1, 2, 0, HIT_QUERY) != 0 {
                self.f_12698c(HIT_QUERY);
                self.ram.w32(HIT_VEC + 4, 0);
                let f1 = self.ram.rf32(HIT_VEC + 4);
                if !(self.ram.rf32(HIT_VEC) == f1 && self.ram.rf32(HIT_VEC + 8) == f1) {
                    let v = self.ram.rv4(HIT_VEC);
                    let len = vsq(v).sqrt();
                    if f20 < len {
                        f20 = len;
                        best = v;
                    }
                }
            }
            s1 += 1;
        }
        if f20 == 0.0 {
            let v = self.ram.r32(s0 + 0x13c);
            self.ram.w32(s0 + 0x13c, v & 0xffff_fffb);
            return 0;
        }
        let v = self.ram.r32(s0 + 0x13c);
        self.ram.w32(s0 + 0x13c, v | 1);
        let push = vadd(self.ram.rv4(s6), best);
        self.ram.wv4(s6, push);
        let n = vnorm(push);
        self.ram.wv4(s0 + 0x170, n);
        self.ram.copy(s0 + 0x160, s6, 16);
        let back = vscale(n, -20.0);
        let p = vadd(self.ram.rv4(s0 + 0x160), back);
        self.ram.wv4(s0 + 0x160, p);
        let model = self.ram.r32(s0 + 0x110);
        let k = self.f_16e40c(model, 3);
        let mats = self.ram.r32(self.ram.r32(s0 + 0x110) + 0x1c);
        let bone = mats.wrapping_add(k << 6).wrapping_add(0x30);
        let p = vadd(self.ram.rv4(s0 + 0x160), self.ram.rv4(bone));
        self.ram.wv4(s0 + 0x160, p);
        let mut mv = self.ram.rv4(s0 + 0x200);
        mv[1] = 0.0;
        let mv = vnorm(mv);
        let n = self.ram.rv4(s0 + 0x170);
        let x = mv[0] * n[0] + mv[1] * n[1];
        let dot = x + mv[2] * n[2];
        if dot < 0.0 {
            if self.ram.rf32(0x0020_bfb4) < -dot {
                let v = self.ram.r32(s0 + 0x12c);
                self.ram.w32(s0 + 0x12c, v | 0x100_0000);
            }
        } else if self.ram.rf32(0x0020_bfb8) < dot {
            let v = self.ram.r32(s0 + 0x12c);
            self.ram.w32(s0 + 0x12c, v | 0x100_0000);
        }
        if self.ram.r32(s0 + 0x13c) & 4 != 0 {
            if self.ram.r32(s0) & 0x4010 != 0x4010 {
                return 1;
            }
            if fp {
                return 0;
            }
        }
        1
    }

    /// 0x13c9f4: the fighter against the stage while thrown or airborne (flag 0x80000 of +0x12c): the floor test
    /// (sphere 0 with the landing effect), sphere 0's deepest wall contact pushed out, the contact normal and point
    /// kept (+0x170, +0x160), flag 0x1000000 of +0x12c when moving into the wall, the model moved (0x1704c4) and
    /// placed (0x16f7f4).
    pub(crate) fn f_13c9f4(&mut self, a0: u32) {
        let s0 = a0;
        if s0 == 0 {
            return;
        }
        let sp = frame_enter(&mut self.ram, 0xb0);
        self.ram.wv4(sp, [0.0; 4]);
        self.ram.wv4(sp + 0x20, [0.0; 4]);
        let spheres = self.ram.r32(self.ram.r32(s0 + 0x158) + 0x3c);
        let v = self.ram.r32(spheres + 0x40);
        self.ram.w32(spheres + 0x40, v & 0xffff_fffe);
        let set = self.ram.r32(s0 + 0x158);
        if self.f_126fd8(set, 0, 0x1000, 1, HIT_QUERY) != 0 {
            let v = self.ram.r32(s0 + 0x13c);
            self.ram.w32(s0 + 0x13c, v | 1);
            self.f_12698c(HIT_QUERY);
            self.ram.w32(HIT_VEC + 4, 0);
            self.ram.copy(sp + 0x20, HIT_VEC, 16);
            let f1 = self.ram.rf32(HIT_VEC + 4);
            if self.ram.rf32(sp + 0x20) == f1 && self.ram.rf32(sp + 0x28) == f1 {
                let v = self.ram.r32(s0 + 0x13c);
                self.ram.w32(s0 + 0x13c, v & 0xffff_fffe);
            }
            self.ram.w32(HIT_VEC + 0x1b8, 1);
            let n = self.ram.r32(s0 + 0x81c);
            self.ram.w32(HIT_VEC + 0x1bc, n);
            self.ram.w32(HIT_VEC + 0x1c0, 0);
            if n != 0 {
                self.f_124d2c(0x200);
            }
        }
        let mut f20 = 0.0f32;
        let mut s1 = 0i32;
        loop {
            let spheres = self.ram.r32(self.ram.r32(s0 + 0x158) + 0x3c);
            let at = spheres.wrapping_add((s1 as u32) << 6);
            let v = self.ram.r32(at);
            self.ram.w32(at, v & 0xffff_fffe);
            let set = self.ram.r32(s0 + 0x158);
            if self.f_126fd8(set, s1 as u32, 4, 0, HIT_QUERY) != 0 {
                self.f_12698c(HIT_QUERY);
                if !(self.ram.rf32(HIT_VEC) == 0.0 && self.ram.rf32(HIT_VEC + 8) == 0.0) {
                    self.ram.w32(HIT_VEC + 4, 0);
                    let len = vsq(self.ram.rv4(HIT_VEC)).sqrt();
                    if f20 < len {
                        f20 = len;
                        self.ram.copy(sp + 0x20, HIT_VEC, 16);
                    }
                }
            }
            s1 += 1;
            if s1 > 0 {
                break;
            }
        }
        if f20 == 0.0 {
            frame_leave(&mut self.ram, sp, 0xb0);
            return;
        }
        let v = self.ram.r32(s0 + 0x13c);
        self.ram.w32(s0 + 0x13c, v | 1);
        let push = vadd(self.ram.rv4(sp), self.ram.rv4(sp + 0x20));
        self.ram.wv4(sp, push);
        let n = vnorm(push);
        self.ram.wv4(s0 + 0x170, n);
        self.ram.copy(s0 + 0x160, sp, 16);
        self.ram.wv4(sp + 0x20, vscale(n, -20.0));
        let p = vadd(self.ram.rv4(s0 + 0x160), self.ram.rv4(sp + 0x20));
        self.ram.wv4(s0 + 0x160, p);
        let model = self.ram.r32(s0 + 0x110);
        let k = self.f_16e40c(model, 3);
        let mats = self.ram.r32(self.ram.r32(s0 + 0x110) + 0x1c);
        let bone = mats.wrapping_add(k << 6).wrapping_add(0x30);
        let p = vadd(self.ram.rv4(s0 + 0x160), self.ram.rv4(bone));
        self.ram.wv4(s0 + 0x160, p);
        self.ram.copy(sp + 0x10, s0 + 0x200, 16);
        self.ram.w32(sp + 0x14, 0);
        let mv = vnorm(self.ram.rv4(sp + 0x10));
        self.ram.wv4(sp + 0x10, mv);
        let n = self.ram.rv4(s0 + 0x170);
        let x = mv[0] * n[0] + mv[1] * n[1];
        let dot = x + mv[2] * n[2];
        if dot < 0.0 {
            if self.ram.rf32(0x0020_bfbc) < -dot {
                let v = self.ram.r32(s0 + 0x12c);
                self.ram.w32(s0 + 0x12c, v | 0x100_0000);
            }
        } else if self.ram.rf32(0x0020_bfc0) < dot {
            let v = self.ram.r32(s0 + 0x12c);
            self.ram.w32(s0 + 0x12c, v | 0x100_0000);
        }
        let m = self.ram.r32(s0 + 0x110);
        self.f_1704c4(m, sp);
        frame_leave(&mut self.ram, sp, 0xb0);
        let m = self.ram.r32(s0 + 0x110);
        self.f_16f7f4(m);
    }

    /// 0x13cde0: both fighters against the stage (0x13c43c, or 0x13c9f4 while flag 0x80000 of +0x12c), the wall
    /// pushes applied: summed onto both when one holds the other (flags 0x40000000 / 0x100000 of +0x128), shared
    /// (3/4 of the other's added) when near a wall (+0x1a8 under 200) and one is held in place, else each its own.
    pub(crate) fn f_13cde0(&mut self, a0: u32) {
        let s1 = a0;
        let s2 = self.ram.r32(s1 + 0x24);
        let v = self.ram.r32(s1 + 0x12c);
        self.ram.w32(s1 + 0x12c, v & 0xfeff_ffff);
        let v = self.ram.r32(s1 + 0x13c);
        self.ram.w32(s1 + 0x13c, v & 0xffff_fff8);
        let v = self.ram.r32(s2 + 0x12c);
        self.ram.w32(s2 + 0x12c, v & 0xfeff_ffff);
        let v = self.ram.r32(s2 + 0x13c);
        self.ram.w32(s2 + 0x13c, v & 0xffff_fff8);
        let sp = frame_enter(&mut self.ram, 0x90);
        self.ram.wv4(sp + 0x10, [0.0; 4]);
        self.ram.wv4(sp + 0x20, [0.0; 4]);
        let mut s3 = 0u32;
        let mut s4 = 0u32;
        if self.ram.r32(s1 + 0x12c) & 0x8_0000 != 0 {
            self.f_13c9f4(s1);
        } else {
            s3 = self.f_13c43c(s1, sp + 0x10);
        }
        if self.ram.r32(s2 + 0x12c) & 0x8_0000 != 0 {
            self.f_13c9f4(s2);
        } else {
            s4 = self.f_13c43c(s2, sp + 0x20);
        }
        if s3 == 0 && s4 == 0 {
            frame_leave(&mut self.ram, sp, 0x90);
            return;
        }
        let mut s0 = 0u32;
        if (self.ram.r32(s1 + 0x128) & 0x4000_0000 != 0 && self.ram.r32(s2 + 0x128) & 0x10_0000 != 0) || (self.ram.r32(s2 + 0x128) & 0x4000_0000 != 0 && self.ram.r32(s1 + 0x128) & 0x10_0000 != 0) {
            s0 = 1;
        }
        if s0 != 0 {
            let v = vadd(self.ram.rv4(sp + 0x10), self.ram.rv4(sp + 0x20));
            self.ram.wv4(sp + 0x10, v);
            let m = self.ram.r32(s1 + 0x110);
            self.f_1704c4(m, sp + 0x10);
            let m = self.ram.r32(s1 + 0x110);
            self.f_16f7f4(m);
            let m = self.ram.r32(s2 + 0x110);
            self.f_1704c4(m, sp + 0x10);
            let m = self.ram.r32(s2 + 0x110);
            self.f_16f7f4(m);
            frame_leave(&mut self.ram, sp, 0x90);
            return;
        }
        s0 = 0;
        let near = (self.ram.rf32(s1 + 0x1a8) as f64) < 200.0;
        if near {
            if s3 != 0 {
                s0 = self.ram.r32(s1 + 0x128) & 0x8000;
            }
            if s4 != 0 {
                s0 = self.ram.r32(s2 + 0x128) & 0x8000;
            }
        }
        if s0 == 0 {
            if s3 != 0 {
                let m = self.ram.r32(s1 + 0x110);
                self.f_1704c4(m, sp + 0x10);
                let m = self.ram.r32(s1 + 0x110);
                self.f_16f7f4(m);
            }
            if s4 != 0 {
                let m = self.ram.r32(s2 + 0x110);
                self.f_1704c4(m, sp + 0x20);
                let m = self.ram.r32(s2 + 0x110);
                self.f_16f7f4(m);
            }
            frame_leave(&mut self.ram, sp, 0x90);
            return;
        }
        if s3 == 0 {
            self.ram.wv4(sp + 0x10, [0.0; 4]);
        }
        if s4 == 0 {
            self.ram.wv4(sp + 0x20, [0.0; 4]);
        }
        if self.ram.r32(s1 + 0x128) & 0x8000 != 0 {
            let m = self.ram.r32(s1 + 0x110);
            self.f_1704c4(m, sp + 0x10);
        } else {
            let v = vadd(vscale(self.ram.rv4(sp + 0x20), 0.75), self.ram.rv4(sp + 0x10));
            self.ram.wv4(sp, v);
            let m = self.ram.r32(s1 + 0x110);
            self.f_1704c4(m, sp);
        }
        let m = self.ram.r32(s1 + 0x110);
        self.f_16f7f4(m);
        if self.ram.r32(s2 + 0x128) & 0x8000 != 0 {
            let m = self.ram.r32(s2 + 0x110);
            self.f_1704c4(m, sp + 0x20);
        } else {
            let v = vadd(vscale(self.ram.rv4(sp + 0x10), 0.75), self.ram.rv4(sp + 0x20));
            self.ram.wv4(sp, v);
            let m = self.ram.r32(s2 + 0x110);
            self.f_1704c4(m, sp);
        }
        let m = self.ram.r32(s2 + 0x110);
        self.f_16f7f4(m);
        frame_leave(&mut self.ram, sp, 0x90);
    }

    /// One fighter alone against the stage (engine: the 4-fighter fights, for a fighter without a partner this
    /// frame): 0x13cde0's part for one fighter, its flags cleared, the stage test (0x13c43c, or 0x13c9f4 while flag
    /// 0x80000 of +0x12c) and its own wall push applied.
    pub(crate) fn stage_contact_alone(&mut self, s1: u32) {
        let v = self.ram.r32(s1 + 0x12c);
        self.ram.w32(s1 + 0x12c, v & 0xfeff_ffff);
        let v = self.ram.r32(s1 + 0x13c);
        self.ram.w32(s1 + 0x13c, v & 0xffff_fff8);
        if self.ram.r32(s1 + 0x12c) & 0x8_0000 != 0 {
            self.f_13c9f4(s1);
            return;
        }
        let sp = frame_enter(&mut self.ram, 0x10);
        self.ram.wv4(sp, [0.0; 4]);
        if self.f_13c43c(s1, sp) != 0 {
            let m = self.ram.r32(s1 + 0x110);
            self.f_1704c4(m, sp);
            let m = self.ram.r32(s1 + 0x110);
            self.f_16f7f4(m);
        }
        frame_leave(&mut self.ram, sp, 0x10);
    }

    /// 0x13d11c: the debug print of the fighter's attack ("ATK %d DMG %d HIT %d %d").
    pub(crate) fn f_13d11c(&mut self, a0: u32) {
        self.f_10feb0(0x001f_ec38);
    }

    /// 0x13d150: the debug collision display of a fighter (the player's debug flags 0x1f4b80 / 0x1f4b82): the
    /// attack spheres (highlighted on a hit), the facing and turn axes, the health and damage bars, the body and
    /// guard spheres, the stage's wall / floor spheres.
    pub(crate) fn f_13d150(&mut self, a0: u32) {
        let s2 = a0;
        let mut s4: u32 = 0;
        if self.ram.ri16(s2 + 4) == 0 {
            s4 = self.ram.ri16(0x001f_4b80) as i32 as u32;
        }
        if self.ram.ri16(s2 + 4) == 1 {
            s4 = self.ram.ri16(0x001f_4b82) as i32 as u32;
        }
        if s4 == 0 {
            return;
        }
        let v = self.ram.r32(0x001f_4320);
        self.ram.w32(0x001f_4320, v & 0xffff_fff7);
        let v = self.ram.r64(0x001f_4e10);
        self.ram.w64(0x001f_4e10, v | 0x200);
        self.f_111738(0, 1, 0);
        self.f_111e68(0x11, 7, 0, 0);
        self.f_11176c(0, 5);
        if s4 & 1 != 0 {
            let model = self.ram.r32(s2 + 0x110);
            let s3 = self.ram.r32(model + 0x1c);
            let p = self.ram.r32(self.ram.r32(self.ram.r32(model + 0x10) + 0x1c) + 0x28);
            let s1 = self.ram.ri16(p) as i32;
            let other = self.ram.r32(s2 + 0x24);
            if self.f_13a130(s2, other) != 0 {
                let set = self.ram.r32(s2 + 0x150);
                self.f_126130(set, 0x6040_40ff);
            }
            let bone = s3.wrapping_add((s1 << 6) as u32);
            // the first argument is the 64-bit 0x00fffffd_00000100 in the program
            self.f_17f864(0x100, bone, 0x4000_00ff, -50.0, -10.0);
            const M1: u32 = 0x001f_40b0;
            const M2: u32 = 0x001f_40f0;
            self.ram.wv4(M1 + 0x30, [0.0, 0.0, 0.0, 1.0]);
            self.ram.wv4(M1 + 0x20, [0.0, 0.0, 1.0, 0.0]);
            self.ram.wv4(M1 + 0x10, [0.0, 1.0, 0.0, 0.0]);
            self.ram.wv4(M1, [1.0, 0.0, 0.0, 0.0]);
            let turn = self.ram.r32(s2 + 0x194).wrapping_add(self.ram.r32(s2 + 0x27c));
            self.f_16e9c4(M1, M1, turn);
            let tilt = 0x4000u32.wrapping_sub(self.ram.r32(s2 + 0x284));
            self.f_16e778(M1, M1, tilt);
            self.ram.copy(M1 + 0x30, bone.wrapping_add(0x30), 16);
            self.ram.wv4(M2 + 0x30, [0.0, 0.0, 0.0, 1.0]);
            self.ram.wv4(M2 + 0x20, [0.0, 0.0, 1.0, 0.0]);
            self.ram.wv4(M2 + 0x10, [0.0, 1.0, 0.0, 0.0]);
            self.ram.wv4(M2, [1.0, 0.0, 0.0, 0.0]);
            let turn = self.ram.r32(s2 + 0x194).wrapping_add(self.ram.r32(s2 + 0x27c));
            self.f_16e9c4(M2, M2, turn);
            self.ram.copy(M2, M2, 0x40);
            self.ram.copy(M2 + 0x30, bone.wrapping_add(0x30), 16);
            let f13 = self.ram.rf32(0x0020_bfc4);
            // the first argument is the 64-bit 0x00ffffff_00000100 in the program
            self.f_17f78c(0x100, M2, 0x4000_ff00, -50.0, f13);
            let f = (-50.0f64 - (self.ram.ri32(s2 + 0x280) as f32) as f64) as f32;
            // the first argument is the 64-bit 0x00fffffe_00000100 in the program
            self.f_17f864(0x100, M1, 0x4000_ff00, f, -10.0);
            let f = (-50.0f64 - (self.ram.ri32(s2 + 0x288) as f32) as f64) as f32;
            // the first argument is the 64-bit 0x00ffffff_00000100 in the program
            self.f_17f864(0x100, M1, 0x40ff_0000, f, -5.0);
            self.f_17f93c(0, bone, 0x4040_4040, 0x4080_8080, -2.0);
        }
        if s4 & 2 != 0 {
            let set = self.ram.r32(s2 + 0x154);
            self.f_126130(set, 0x40ff_0000);
        }
        if s4 & 4 != 0 {
            let set = self.ram.r32(s2 + 0x158);
            self.f_126130(set, 0x4000_ff00);
        }
        if self.ram.ri16(s2 + 4) == 0 && self.ram.r32(0x001f_4b74) & 0x20 != 0 {
            self.f_1264fc(2, 0, 0x4080_8000, HIT_QUERY);
            self.f_1264fc(0x1000, 0, 0x4000_8080, HIT_QUERY);
            self.f_1264fc(4, 0, 0x4080_8080, HIT_QUERY);
        }
        let v = self.ram.r32(0x001f_4320);
        self.ram.w32(0x001f_4320, v | 8);
        let v = self.ram.r64(0x001f_4e10);
        self.ram.w64(0x001f_4e10, v & !0x200);
    }

    /// 0x13d558: the fighter's health set up for the round (a1: 0 the first round, 1 / 2 the next ones, 3 a
    /// handicap restart): the recovery rate, the health from the fighter's data (+0x18's +0x2e) scaled by the
    /// handicap (+0x16 percent), the beast gauge (+0x264: 0x1e00, full in practice mode).
    pub(crate) fn f_13d558(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 0x24c, 10);
        let k = a1 as i32;
        let hc = self.ram.ri16(a0 + 0x16) as i32;
        if k < 3 {
            if k <= 0 {
                if k != 0 {
                    return;
                }
                self.ram.w32(a0 + 0x264, 0x1e00);
                if self.ram.ri16(0x001f_5294) == 4 {
                    self.ram.w32(a0 + 0x264, 0x3bff);
                }
            }
            self.ram.w32(a0 + 0x244, 0);
            self.ram.w32(a0 + 0x240, 0);
            self.ram.w32(a0 + 0x248, 0);
            let d = self.ram.r32(a0 + 0x18);
            if d != 0 {
                let h = self.ram.ri16(d + 0x2e) as i32;
                if h != 0 {
                    self.ram.wi32(a0 + 0x244, h);
                    self.ram.wi32(a0 + 0x240, h);
                    self.ram.wi32(a0 + 0x248, h);
                }
            }
            let v = hc.wrapping_mul(self.ram.ri32(a0 + 0x254)).wrapping_div(100);
            self.ram.wi32(a0 + 0x254, v);
            if self.ram.ri32(a0 + 0x264) == -1 {
                self.ram.w32(a0 + 0x264, 0);
            }
        } else {
            if k != 3 {
                return;
            }
            let v = hc.wrapping_mul(self.ram.ri32(a0 + 0x254)).wrapping_div(100);
            self.ram.wi32(a0 + 0x254, v);
            self.ram.wi32(a0 + 0x244, v);
            self.ram.wi32(a0 + 0x240, v);
            self.ram.wi32(a0 + 0x248, v);
            if self.ram.ri32(a0 + 0x264) != -2 {
                self.ram.w32(a0 + 0x264, 0x1e00);
            }
            let v = self.ram.r32(a0 + 0x12c);
            self.ram.w32(a0 + 0x12c, v | 0x20_0000);
        }
    }

    /// 0x13d674: the fighter's health counters cleared and its health set up (0x13d558 with the caller's a1).
    pub(crate) fn f_13d674(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 0x250, 0);
        self.ram.w32(a0 + 0x258, 0);
        self.ram.w32(a0 + 0x25c, 0);
        self.ram.w32(a0 + 0x260, 0);
        self.ram.w32(a0 + 0x268, 0);
        self.f_13d558(a0, a1);
    }

    /// 0x13d6a0: 1 when the beast gauge (+0x264) is at least 0x1e00 (beast change possible).
    pub(crate) fn f_13d6a0(&mut self, a0: u32) -> u32 {
        (self.ram.ri32(a0 + 0x264) >= 0x1e00) as u32
    }

    /// 0x13d6b0: 1 when the beast gauge (+0x264) is not negative.
    pub(crate) fn f_13d6b0(&mut self, a0: u32) -> u32 {
        (self.ram.ri32(a0 + 0x264) >= 0) as u32
    }

    /// 0x13d6c0: the beast gauge (+0x264) raised by a1 (three times when the health is above 80%), with the gauge
    /// sound and flash effect when it reaches 0x1e00 and when it fills (0x3bff, the limit).
    pub(crate) fn f_13d6c0(&mut self, a0: u32, a1: u32) {
        let s0 = a0;
        if self.ram.ri32(s0 + 0x264) < 0 {
            return;
        }
        let den = self.ram.ri32(s0 + 0x254);
        let pct = if den == 0 { 0 } else { self.ram.ri32(s0 + 0x244).wrapping_mul(100).wrapping_div(den) };
        let f0 = self.ram.ri32(s0 + 0x264) as f32;
        let f1 = if pct < 0x51 { a1 as i32 as f32 } else { a1 as i32 as f32 * 3.0 };
        let s1 = (f0 + f1) as i32;
        if self.ram.ri32(s0 + 0x264) < 0x1e00 && s1 >= 0x1e00 {
            self.f_1c5128(0x300, 0x12d);
            self.ram.w32(HIT_VEC + 0x1b8, 0);
            self.ram.w32(HIT_VEC + 0x1d0, s0);
            self.ram.w32(HIT_VEC + 0x1ac, 0);
            self.ram.w32(HIT_VEC + 0x1b0, 0x16);
            self.f_124d98(0x800, 1);
        }
        if self.ram.ri32(s0 + 0x264) < 0x3bff && s1 >= 0x3bff {
            self.f_1c5128(0x300, 0x12d);
            self.ram.w32(HIT_VEC + 0x1b8, 1);
            self.ram.w32(HIT_VEC + 0x1d0, s0);
            self.ram.w32(HIT_VEC + 0x1ac, 0);
            self.ram.w32(HIT_VEC + 0x1b0, 0x16);
            self.f_124d98(0x800, 1);
        }
        let s1 = if s1 < 0x3c00 { s1 } else { 0x3bff };
        self.ram.wi32(s0 + 0x264, s1);
    }

    /// 0x13d820: the beast gauge (+0x264) lowered by a1 (a negative amount), -1 at the bottom; nothing while
    /// negative.
    pub(crate) fn f_13d820(&mut self, a0: u32, a1: u32) {
        let v = self.ram.ri32(a0 + 0x264);
        if v < 0 {
            return;
        }
        let n = (v as f32 + a1 as i32 as f32) as i32;
        self.ram.wi32(a0 + 0x264, if -1 < n { n } else { -1 });
    }

    /// 0x13d86c: the fighter's health and beast gauge for the frame: the debug health modes (gp-0x6900), the beast
    /// gauge's change (+0x268) or drain in beast form, the red (recoverable) health's recovery, the damage taken
    /// (+0x258) applied with the pad's rumble; 1 when the fighter is knocked out by it (flags set, health -1).
    pub(crate) fn f_13d86c(&mut self, a0: u32) -> u32 {
        let s0 = a0;
        let gpv = |m: &Machine| m.ram.ri32(0x0020_d5f0);
        let r = |m: &Machine, o: u32| m.ram.ri32(s0 + o);
        let w = |m: &mut Machine, o: u32, v: i32| m.ram.wi32(s0 + o, v);
        let g = gpv(self);
        if g != 0 && g == 8 {
            let v1 = self.ram.r32(s0 + 0x128);
            if v1 & 0x600_0880 == 0 && v1 & 0x3_0000 != 0 {
                let v = r(self, 0x254).wrapping_add(1);
                w(self, 0x258, v);
            }
            if r(self, 0x258) != r(self, 0x254).wrapping_add(1) {
                w(self, 0x258, 0);
            }
        }
        if r(self, 0x244) < 0 {
            w(self, 0x258, 0);
            return 0;
        }
        if self.ram.r32(s0 + 0x130) & 0x81_0000 != 0 {
            w(self, 0x258, 0);
            return 0;
        }
        if self.ram.r32(s0) & 9 != 1 {
            w(self, 0x258, 0);
            return 0;
        }
        if r(self, 0x264) != -2 {
            let h = self.ram.ri16(s0 + 0x12) as i32;
            if (if h < 0 { h + 0xf } else { h }) >> 4 == 3 {
                // in beast form
                let skip = self.ram.r8(0x001f_4218) == 9 && self.ram.r32(s0 + 0x124) & 2 != 0;
                if !skip {
                    if self.ram.r32(s0 + 0x128) & 0x100_0000 == 0 {
                        let v = r(self, 0x264).wrapping_sub(0x15);
                        w(self, 0x264, v);
                        if v < 0 {
                            w(self, 0x264, -2);
                        }
                    }
                    let g = gpv(self);
                    if g == 7 {
                        let v = r(self, 0x264).wrapping_add(0x15);
                        w(self, 0x264, v);
                    }
                }
            } else {
                let a1 = r(self, 0x268);
                if a1 < 0 {
                    self.f_13d820(s0, a1 as u32);
                    w(self, 0x268, 0);
                } else if a1 > 0 {
                    self.f_13d6c0(s0, a1 as u32);
                    w(self, 0x268, 0);
                }
                if self.ram.r16(s0 + 0x12) & 0xf0 == 0 {
                    if self.f_13d6b0(s0) != 0 && self.ram.r32(s0 + 0x13c) & 0x8000 == 0 {
                        self.f_13d6c0(s0, 1);
                    } else if self.ram.r32(s0 + 0x128) & 0x8000 == 0 {
                        w(self, 0x264, 0);
                    }
                }
            }
        }
        if r(self, 0x240) < r(self, 0x248) {
            let v = r(self, 0x240).wrapping_add(1);
            w(self, 0x240, v);
        }
        if self.ram.r16(s0 + 0x12) & 0xf0 != 0 && self.ram.r32(s0 + 0x128) & 0x1000_8000 == 0 {
            let a1 = r(self, 0x248);
            let a2 = r(self, 0x244);
            if a1 < a2 {
                let a0v = r(self, 0x250).wrapping_add(r(self, 0x24c));
                w(self, 0x250, a0v);
                if a0v >= 0x100 {
                    let q = (if a0v < 0 { a0v.wrapping_add(0xff) } else { a0v }) >> 8;
                    let v = a2.wrapping_sub(q);
                    w(self, 0x244, v);
                    if v < a1 {
                        w(self, 0x244, a1);
                    }
                    let b = self.ram.r8(s0 + 0x250) as i32;
                    w(self, 0x250, b);
                }
            }
        }
        if r(self, 0x258) != 0 {
            let g = gpv(self);
            match g {
                1 => {
                    let v = r(self, 0x254).wrapping_add(1);
                    w(self, 0x244, v);
                }
                4 | 6 => {
                    let v = r(self, 0x258).wrapping_shl(1);
                    w(self, 0x258, v);
                }
                5 => {
                    if r(self, 0x258) >= 2 {
                        let v = (r(self, 0x258) as f32 * self.ram.rf32(0x0020_bfc8)) as i32;
                        w(self, 0x258, v);
                    }
                }
                _ => {}
            }
            let a3 = r(self, 0x258);
            let v0;
            if a3 < 0 {
                if self.ram.ri16(s0 + 0xa) == 0 {
                    let pad = self.ram.ri16(s0 + 4) as i32 as u32;
                    self.f_11f550(pad, 1, 5, (a3.wrapping_neg().wrapping_add(0x40)) as u32, 0);
                }
                if self.ram.r32(s0 + 0x124) & 2 == 0 {
                    let d = r(self, 0x258);
                    let v = r(self, 0x244).wrapping_sub(d);
                    w(self, 0x244, v);
                    let q = d.wrapping_mul(0x3c).wrapping_div(100);
                    let v = r(self, 0x248).wrapping_sub(q);
                    w(self, 0x248, v);
                } else {
                    let v = r(self, 0x240).wrapping_sub(r(self, 0x258));
                    w(self, 0x240, v);
                }
                if r(self, 0x254) < r(self, 0x248) {
                    let v = r(self, 0x254);
                    w(self, 0x248, v);
                }
                if r(self, 0x254) < r(self, 0x244) {
                    let v = r(self, 0x254);
                    w(self, 0x244, v);
                }
                v0 = r(self, 0x258).wrapping_neg();
            } else {
                let t0 = a3;
                if t0 == 0 {
                    return self.f_13d86c_end(s0);
                }
                if self.ram.ri16(s0 + 0xa) == 0 {
                    let mut t = t0.wrapping_mul(4).wrapping_add(0x40);
                    if t >= 0x100 {
                        t = 0xff;
                    }
                    let pad = self.ram.ri16(s0 + 4) as i32 as u32;
                    self.f_11f58c(pad, 0xf, 1, 0xf, t as u32);
                }
                if self.ram.r32(s0 + 0x124) & 2 == 0 {
                    let d = r(self, 0x258);
                    let v = r(self, 0x244).wrapping_add(d);
                    w(self, 0x244, v);
                    let q = d.wrapping_mul(0x3c).wrapping_div(100);
                    let v = q.wrapping_add(r(self, 0x248));
                    w(self, 0x248, v);
                } else {
                    let v = r(self, 0x240).wrapping_add(r(self, 0x258));
                    w(self, 0x240, v);
                }
                if r(self, 0x254) < r(self, 0x248) {
                    let v = r(self, 0x254);
                    w(self, 0x248, v);
                }
                v0 = r(self, 0x258);
            }
            w(self, 0x260, v0);
            w(self, 0x258, 0);
        }
        self.f_13d86c_end(s0)
    }

    /// The end of 0x13d86c (from 0x13dcd4): the damage dropped outside beast form's hit states, the knock-out.
    fn f_13d86c_end(&mut self, s0: u32) -> u32 {
        if self.ram.r16(s0 + 0x12) & 0xf0 != 0 && self.ram.r64(s0 + 0x128) & 0x6000_0000_1000_8000 == 0 {
            self.ram.w32(s0 + 0x260, 0);
            self.ram.w32(s0 + 0x258, 0);
        }
        if self.ram.ri32(s0 + 0x244) <= self.ram.ri32(s0 + 0x254) {
            return 0;
        }
        if self.ram.ri16(s0 + 0xa) == 0 {
            let pad = self.ram.ri16(s0 + 4) as i32 as u32;
            self.f_11f58c(pad, 0x78, 1, 0x78, 0xff);
        }
        let v = self.ram.r32(s0 + 0x12c);
        self.ram.w32(s0 + 0x12c, v | 0x20_0000);
        let v = self.ram.r32(s0);
        self.ram.w32(s0, v | 0x10);
        self.ram.wi32(s0 + 0x244, -1);
        self.ram.wi32(s0 + 0x248, -1);
        self.ram.wi32(s0 + 0x240, -1);
        self.ram.wi32(s0 + 0x298, -1);
        1
    }

    /// 0x13dd9c: the beast gauge's gain from an attack that hit (flag 0x800 of +0x13c, in human form, not blocked):
    /// the attack's strength (+0x280) / 8 x 60 added to the pending change (+0x268), 480 more for move 0x2d.
    pub(crate) fn f_13dd9c(&mut self, a0: u32) {
        let v1 = self.ram.r32(a0 + 0x13c);
        if v1 & 0x800 == 0 || self.ram.r16(a0 + 0x12) & 0xf0 != 0 || v1 & 0x8000 != 0 {
            return;
        }
        let s = self.ram.ri32(a0 + 0x280);
        let q = (if s < 0 { s.wrapping_add(7) } else { s }) >> 3;
        let v = q.wrapping_mul(0x3c).wrapping_add(self.ram.ri32(a0 + 0x268));
        self.ram.wi32(a0 + 0x268, v);
        if self.ram.ri32(a0 + 0x234) == 0x2d {
            self.ram.wi32(a0 + 0x268, v.wrapping_add(0x1e0));
        }
    }

    /// 0x13de0c: the debug print of the fighter's health and beast gauge ("REMAIN", "MAX", "BEAST" lines).
    pub(crate) fn f_13de0c(&mut self, a0: u32) {
        self.f_10feb0(0x001f_ecc8);
        self.f_10feb0(0x001f_ece8);
        self.f_10feb0(0x001f_ed00);
    }

    /// 0x13df38: the pad's buttons (a1) mapped by the player's button configuration (a0: eight masks for the bits
    /// 0x80 0x40 0x20 0x10 8 2 4 1; the direction bits 0xf000 kept); in the fixed mode (0x1f4218 = 9) the four
    /// face buttons as they are (0x10 as 0x18).
    pub(crate) fn f_13df38(&mut self, a0: u32, a1: u32) -> u32 {
        let a1 = a1 & 0xffff;
        let mut a2 = a1 & 0xf000;
        if self.ram.r8(0x001f_4218) == 9 {
            if a1 & 0x80 != 0 {
                a2 |= 0x80;
            }
            if a1 & 0x40 != 0 {
                a2 |= 0x40;
            }
            if a1 & 0x20 != 0 {
                a2 |= 0x20;
            }
            if a1 & 0x10 != 0 {
                a2 |= 0x18;
            }
        } else {
            for (bit, off) in [(0x80u32, 0u32), (0x40, 2), (0x20, 4), (0x10, 6), (8, 8), (2, 0xa), (4, 0xc), (1, 0xe)] {
                if a1 & bit != 0 {
                    a2 |= self.ram.r16(a0 + off) as u32;
                }
            }
        }
        a2
    }

    /// 0x13e02c: the button timers cleared: the sixteen held counts 0, the sixteen release counts 100, the two
    /// frame counters (+0x80, +0x84) 0.
    pub(crate) fn f_13e02c(&mut self, a0: u32) {
        for i in 0..16u32 {
            self.ram.w32(a0 + i * 4, 0);
            self.ram.w32(a0 + 0x40 + i * 4, 100);
        }
        self.ram.w32(a0 + 0x80, 0);
        self.ram.w32(a0 + 0x84, 0);
    }

    /// 0x13e06c: the direction buttons' timers (bits 12..15) cleared (held 0, released 100), +0x80 0.
    pub(crate) fn f_13e06c(&mut self, a0: u32) {
        for i in 12..16u32 {
            self.ram.w32(a0 + i * 4, 0);
            self.ram.w32(a0 + 0x40 + i * 4, 100);
        }
        self.ram.w32(a0 + 0x80, 0);
    }

    /// 0x13e0a8: the pad history cleared (its two cursors, its age, its sixteen entries).
    pub(crate) fn f_13e0a8(&mut self, a0: u32) {
        self.ram.w16(a0 + 0xa8, 0);
        self.ram.w16(a0 + 0xaa, 0);
        self.ram.w16(a0 + 0xac, 0);
        for i in 0..16u32 {
            self.ram.w16(a0 + 0x88 + i * 2, 0);
        }
    }

    /// 0x13e0e0: the fighter's pad words cleared (previous, held, pressed, released, short, recent, long).
    pub(crate) fn f_13e0e0(&mut self, a0: u32) {
        for off in [0x36cu32, 0x36e, 0x370, 0x372, 0x374, 0x376, 0x378] {
            self.ram.w16(a0 + off, 0);
        }
    }

    /// 0x13e100: the fighter's input state reset: pad words, button timers, pad history, (0x138960, 0x138928), the
    /// command matcher, the throw and escape records.
    pub(crate) fn f_13e100(&mut self, a0: u32) {
        let s0 = a0;
        self.f_13e0e0(s0);
        let s1 = s0 + 0x2bc;
        self.f_13e02c(s1);
        self.f_13e0a8(s1);
        self.f_138960(s0);
        self.f_138928(s0 + 0x508);
        self.f_13ea54(s0);
        self.f_13ea20(s0 + 0x37a);
        // a1 is not read by these two
        self.f_13ea7c(s0, 0);
        self.f_13ea94(s0, 0);
    }

    /// 0x13e170: the beast charge input: 0 none, 1 when the beast button (0x2000) is held with the short press of
    /// 0x10 for less frames than 0x1f4ba6, else 2.
    pub(crate) fn f_13e170(&mut self, a0: u32) -> u32 {
        let held = self.ram.r16(a0 + 0x36e) & 0x2000 != 0 || self.ram.r16(a0 + 0x374) & 0x2000 != 0;
        if !held || self.ram.r16(a0 + 0x374) & 0x10 == 0 {
            return 0;
        }
        let lim = self.ram.ri16(0x001f_4ba6) as i64 as u64;
        let n = self.ram.ri32(a0 + 0x340) as i64 as u64;
        if n < lim {
            1
        } else {
            2
        }
    }

    /// 0x13e1c4: the frame counter +0x340 cleared unless flag 0x200 of +0x128.
    pub(crate) fn f_13e1c4(&mut self, a0: u32) {
        if self.ram.r32(a0 + 0x128) & 0x200 == 0 {
            self.ram.w32(a0 + 0x340, 0);
        }
    }

    /// 0x13e1e0: 1 when the 0x1000 button is held and has been for less than 16 frames.
    pub(crate) fn f_13e1e0(&mut self, a0: u32) -> u32 {
        if self.ram.r16(a0 + 0x36e) & 0x1000 != 0 && self.ram.r32(a0 + 0x334) < 0x10 {
            1
        } else {
            0
        }
    }

    /// 0x13e20c: the button timers for the frame: per button the held count (+0x2bc) and the released count
    /// (+0x2fc), the masks of buttons pressed again soon (+0x376), released less than 5 frames ago (+0x374), held
    /// 3 frames or more (+0x378); the frame counters +0x340 (to 1000) and +0x33c (frames without a press).
    pub(crate) fn f_13e20c(&mut self, a0: u32) {
        let s1 = a0;
        let s0 = s1 + 0x2bc;
        let (mut s2, mut s4, mut s3) = (0u32, 0u32, 0u32);
        let a2 = s0 + 0x40;
        for a1 in 0..16u32 {
            let bit = 1u32 << a1;
            let held = s0 + a1 * 4;
            let rel = a2 + a1 * 4;
            if self.ram.r16(s1 + 0x370) as u32 & bit != 0 {
                let v1 = self.ram.r32(rel);
                if v1 <= self.ram.r32(s0 + 0x80) && v1 < 0xc {
                    s2 = (s2 | bit) & 0xffff;
                }
                self.ram.w32(rel, 0);
                self.ram.w32(held, 0);
            } else {
                if self.ram.r16(s1 + 0x36e) as u32 & bit != 0 {
                    let v = self.ram.r32(held).wrapping_add(1);
                    self.ram.w32(held, v);
                    if v < 0x11 && self.ram.r16(s1 + 0x376) as u32 & bit != 0 {
                        s2 = (s2 | bit) & 0xffff;
                    }
                } else {
                    self.ram.w32(held, 0);
                }
                let v = self.ram.r32(rel).wrapping_add(1);
                self.ram.w32(rel, v);
            }
            if self.ram.r32(rel) < 5 {
                s4 = (s4 | bit) & 0xffff;
            }
            if self.ram.r32(held) >= 3 {
                s3 = (s3 | bit) & 0xffff;
            }
        }
        let v1 = self.ram.r32(s0 + 0x84);
        if v1 < 1000 {
            self.ram.w32(s0 + 0x84, v1 + 1);
        }
        self.f_13e170(s1);
        if self.ram.r16(s1 + 0x370) == 0 {
            let v = self.ram.r32(s0 + 0x80).wrapping_add(1);
            self.ram.w32(s0 + 0x80, v);
        } else {
            self.ram.w32(s0 + 0x80, 0);
        }
        self.ram.w16(s1 + 0x378, s3 as u16);
        self.ram.w16(s1 + 0x374, s4 as u16);
        self.ram.w16(s1 + 0x376, s2 as u16);
    }

    /// 0x13e3b0: the pad history (sixteen entries at +0x344, cursors +0x364 / +0x366, age +0x368): cleared when a
    /// button is pressed after 60 quiet frames, a new entry (the held direction and buttons) when a button is
    /// pressed or the direction changes.
    pub(crate) fn f_13e3b0(&mut self, a0: u32) {
        let s0 = a0 + 0x2bc;
        let s2 = self.ram.r16(a0 + 0x36e) & 0xf0f0;
        let s1 = self.ram.r16(a0 + 0x370) & 0xf0f0;
        if self.ram.ri16(s0 + 0xac) >= 0x3c && s1 != 0 {
            self.f_13e0a8(s0);
        }
        if s1 != 0 {
            self.ram.w16(s0 + 0xac, 0);
        } else if self.ram.ri16(s0 + 0xac) < 0x3d {
            let v = self.ram.r16(s0 + 0xac).wrapping_add(1);
            self.ram.w16(s0 + 0xac, v);
        }
        let a = rem16(self.ram.ri16(s0 + 0xa8) as i32);
        self.ram.w16(s0 + 0xa8, a as u16);
        let b = rem16(self.ram.ri16(s0 + 0xaa) as i32);
        self.ram.w16(s0 + 0xaa, b as u16);
        if s1 == 0 {
            let v1 = s2 & 0xf000;
            if v1 == 0 {
                return;
            }
            let idx = (b as i16 as i32) << 1;
            if self.ram.r16(s0.wrapping_add(idx as u32) + 0x88) & 0xf000 == v1 {
                return;
            }
        }
        let v = rem16(self.ram.r16(s0 + 0xaa).wrapping_add(1) as i16 as i32);
        self.ram.w16(s0 + 0xaa, v as u16);
        if v as i16 == self.ram.ri16(s0 + 0xa8) {
            let w = rem16(self.ram.r16(s0 + 0xa8).wrapping_add(1) as i16 as i32);
            self.ram.w16(s0 + 0xa8, w as u16);
        }
        let idx = (self.ram.ri16(s0 + 0xaa) as i32) << 1;
        self.ram.w16(s0.wrapping_add(idx as u32) + 0x88, s2);
    }

    /// 0x13e51c: the fighter's pad for the frame from the raw buttons a1: mapped (0x13df38), left and right swapped
    /// when facing the other way (from the camera's angle 0x120c5c), the guard and beast bits adjusted by the
    /// fighter's state, the CPU / replay filter (0x1406fc); the previous, held, pressed and released words (+0x36c..
    /// +0x372).
    pub(crate) fn f_13e51c(&mut self, a0: u32, a1: u32) {
        let s0 = a0;
        let mut s1 = a1 & 0xffff;
        let f12 = self.ram.rf32(0x001f_4558);
        let f13 = self.ram.rf32(0x001f_4578);
        let v = self.f_120c5c(f12, f13);
        let v1 = v.wrapping_neg();
        let mut s2 = 0u32;
        let mut a1 = 0u32;
        let r124 = |m: &Machine| m.ram.r32(s0 + 0x124);
        'l650: {
            if self.ram.r32(s0) & 0x10 != 0 {
                break 'l650;
            }
            a1 = s1;
            let w = if self.ram.r32(s0 + 0x12c) & 0x40 != 0 || self.ram.r32(s0 + 0x130) & 0x10 != 0 { self.ram.r32(s0 + 0x190) } else { self.ram.r32(s0 + 0x194) };
            let t = v1.wrapping_add(w) as u16 as i16;
            s2 = (t >= 0) as u32;
            if self.ram.r32(s0 + 0x13c) & 0x2000 != 0 {
                s2 = (s2 == 0) as u32;
            }
            if self.ram.r32(s0) & 2 != 0 {
                break 'l650;
            }
            if self.ram.r8(0x001f_4218) == 9 && s1 & 0xe != 0 {
                s1 = 0;
            }
            let cfg = 0x001f_5c48u32.wrapping_add(((self.ram.ri16(s0 + 4) as i32) << 4) as u32);
            a1 = self.f_13df38(cfg, s1);
            if s2 != 0 {
                s1 = a1 & 0x5fff;
                if a1 & 0x8000 != 0 {
                    s1 |= 0x2000;
                }
                if a1 & 0x2000 != 0 {
                    s1 = (s1 | 0x8000) & 0xffff;
                }
                a1 = s1;
            }
            if self.ram.r32(s0 + 0x130) & 0x40_0000 != 0 {
                break 'l650;
            }
            if r124(self) & 1 != 0 || a1 & 0x10 != 0 {
                a1 = (a1 | 0x400) & 0xffff;
            }
        }
        if r124(self) & 1 != 0 && a1 & 0x8000 != 0 {
            a1 = (a1 | 0x10) & 0xffff;
        }
        if (self.ram.r32(s0 + 0x130) as i32) < 0 {
            a1 &= 0xff4;
        }
        if self.ram.r32(s0 + 0x130) & 0x2_0000 != 0 {
            a1 &= 0xf00b;
        }
        if s2 != 0 {
            a1 = (a1 | 0x200) & 0xffff;
        }
        let pad = self.ram.ri16(s0 + 4) as i32 as u32;
        let mut a1 = self.f_1406fc(pad, a1) & 0xffff;
        let v1 = self.ram.r32(s0 + 0x28);
        if v1 != 0 {
            let a0v = self.ram.r32(v1);
            if a0v & 0x10_0000 != 0 {
                self.ram.w32(v1, a0v & 0xffef_ffff);
                a1 &= 0xf14;
            }
        }
        let old = self.ram.r16(s0 + 0x36e) as u32;
        self.ram.w16(s0 + 0x36c, old as u16);
        self.ram.w16(s0 + 0x36e, a1 as u16);
        let x = a1 ^ old;
        self.ram.w16(s0 + 0x370, (a1 & x) as u16);
        self.ram.w16(s0 + 0x372, (x & old) as u16);
    }

    /// 0x13e710: the debug print of the fighter's pad words.
    pub(crate) fn f_13e710(&mut self, a0: u32) {
        self.f_10feb0(0x001f_ed38);
    }

    /// 0x13e74c: the debug print of the pad history: each entry's direction and its four face buttons.
    pub(crate) fn f_13e74c(&mut self, a0: u32) {
        let a0 = a0 + 0x2bc;
        let mut s0 = rem16(self.ram.ri16(a0 + 0xa8) as i32);
        let s1 = a0 + 0x88;
        let ent = |m: &Machine, s0: i32| m.ram.r16(s1.wrapping_add((s0 << 1) as u32)) as u32;
        for s3 in 0..16 {
            let s = match ent(self, s0) & 0xf000 {
                0 => 0x0020_cc50,
                0x1000 => 0x0020_cc68,
                0x2000 => 0x0020_cc58,
                0x3000 => 0x0020_cc78,
                0x4000 => 0x0020_cc70,
                0x6000 => 0x0020_cc80,
                0x8000 => 0x0020_cc60,
                0x9000 => 0x0020_cc88,
                0xc000 => 0x0020_cc90,
                _ => 0x0020_cc98,
            };
            self.f_10feb0(s);
            for (bit, s) in [(0x80u32, 0x0020_cca0u32), (0x40, 0x0020_cca8), (0x20, 0x0020_ccb0), (0x10, 0x0020_ccb8)] {
                let s = if ent(self, s0) & bit != 0 { s } else { 0x0020_cc50 };
                self.f_10feb0(s);
            }
            self.f_10feb0(0x0020_ccc0);
            if s3 == 7 {
                self.f_10feb0(0x0020_ccc8);
            }
            s0 = rem16(s0 + 1);
        }
        self.f_10feb0(0x0020_ccc8);
    }

    /// 0x13ea20: the command matcher's 48 states (four halves each: step, frames in the step, frames waited,
    /// total frames) cleared.
    pub(crate) fn f_13ea20(&mut self, a0: u32) {
        for i in 0..0x30u32 {
            let at = a0 + i * 8;
            self.ram.w16(at, 0);
            self.ram.w16(at + 2, 0);
            self.ram.w16(at + 4, 0);
            self.ram.w16(at + 6, 0);
        }
    }

    /// 0x13ea54: the command found for the frame (+0x500..+0x506) cleared and the matcher's states cleared.
    pub(crate) fn f_13ea54(&mut self, a0: u32) {
        self.ram.w32(a0 + 0x500, 0);
        self.ram.w16(a0 + 0x504, 0);
        self.ram.w16(a0 + 0x506, 0);
        self.f_13ea20(a0 + 0x37a);
    }

    /// 0x13ea7c: the throw command record (+0x7d8) cleared (its priority +0x7dc and index +0x7e4 -1).
    pub(crate) fn f_13ea7c(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 0x7d8, 0);
        self.ram.w16(a0 + 0x7dc, 0xffff);
        self.ram.w16(a0 + 0x7de, 0);
        self.ram.w16(a0 + 0x7e4, 0xffff);
    }

    /// 0x13ea94: the escape command record (+0x7e8) cleared (its priority +0x7ec -1).
    pub(crate) fn f_13ea94(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 0x7e8, 0);
        self.ram.w16(a0 + 0x7ec, 0xffff);
        self.ram.w16(a0 + 0x7ee, 0);
        self.ram.w32(a0 + 0x7f0, 0);
    }

    /// 0x13eaac: the fighter's command table (+0x4fc) set to a1.
    pub(crate) fn f_13eaac(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 0x4fc, a1);
    }

    /// 0x13eab4: nothing.
    pub(crate) fn f_13eab4(&mut self) {}

    /// 0x13eabc: the command matcher: each of the fighter's commands (+0x4fc: 48 records of 0x14 bytes, flags,
    /// priority, data, frames limit, steps) stepped through its input steps against the pad words, with its state
    /// at +0x37a; a completed command kept as the frame's command (+0x500), throw (+0x7d8) or escape (+0x7e8) when
    /// it is allowed now and outranks the one found.
    pub(crate) fn f_13eabc(&mut self, a0: u32) {
        let s0 = a0;
        let mut s1 = self.ram.r32(s0 + 0x4fc);
        if s1 == 0 {
            return;
        }
        let mut s2 = s0 + 0x37a;
        if self.ram.r32(s0 + 0x128) & 0x8000 != 0 {
            return;
        }
        // the program's s4 (the pad word a step is matched against) lives on across the records
        let mut s4: u32 = 0;
        let mut s5: i32 = 0;
        loop {
            let v1 = self.ram.r32(s1);
            if v1 == 0 {
                return;
            }
            let run = !(v1 & 0x10_0000 != 0 && self.ram.r8(0x001f_430e) == 0);
            if run {
                self.f_13eabc_command(s0, s1, s2, s5, &mut s4);
            }
            s2 += 8;
            s5 += 1;
            if s5 >= 0x30 {
                return;
            }
            s1 += 0x14;
        }
    }

    /// One command of 0x13eabc (s0 the fighter, s1 the command, s2 its state, s5 its index).
    fn f_13eabc_command(&mut self, s0: u32, s1: u32, s2: u32, s5: i32, s4: &mut u32) {
        let lh = |m: &Machine, a: u32| m.ram.ri16(a) as i32;
        loop {
            let mut v1 = lh(self, s2) - 1;
            if v1 < 0 {
                v1 = 0;
            }
            let mut s3 = (v1.wrapping_mul(10) as u32).wrapping_add(self.ram.r32(s1 + 0x10));
            if s3 != 0 {
                let t = self.ram.r32(self.ram.r32(s0 + 0x1c) + 0x18);
                s3 = s3.wrapping_add(self.ram.r32(t + 0x5c));
            }
            let kind = self.ram.ri16(s3 + 4) as i32 as u32;
            // 0x13ef4c: v0 = +0x12 (then 0x13ef50), or straight to 0x13efdc
            let mut to_fdc = false;
            if kind < 10 {
                match kind {
                    0 => {
                        self.f_13eabc_done(s0, s1, s2, s5);
                        return;
                    }
                    1 => *s4 = self.ram.r16(s0 + 0x36e) as u32,
                    2 => *s4 = self.ram.r16(s0 + 0x370) as u32,
                    3 => *s4 = self.ram.r16(s0 + 0x374) as u32,
                    4 => *s4 = self.ram.r16(s0 + 0x378) as u32,
                    5 => *s4 = self.ram.r16(s0 + 0x376) as u32,
                    6 => {
                        *s4 = (self.ram.r16(s0 + 0x36e) as u32 & 0xf000) | (self.ram.r16(s0 + 0x370) as u32 & 0xe8);
                    }
                    7 => {
                        let v = self.ram.r16(s0 + 0x370) as u32 & 0xe8;
                        *s4 = self.ram.r16(s0 + 0x374) as u32;
                        if v != 0xc0 && v != 0x88 {
                            to_fdc = true;
                        }
                    }
                    8 => {
                        *s4 = (self.ram.r16(s0 + 0x36e) as u32 & 0xf000) | (self.ram.r16(s0 + 0x374) as u32 & 0xe8);
                    }
                    _ => {
                        *s4 = (self.ram.r16(s0 + 0x36e) as u32 & 0xf020) | (self.ram.r16(s0 + 0x370) as u32 & 0xc8);
                    }
                }
            }
            let v0: u32;
            if !to_fdc {
                if self.ram.r16(s0 + 0x12) & 0xf0 == 0 {
                    if self.f_13d6a0(s0) == 0 {
                        *s4 &= 0xffdf;
                    }
                }
                let matched = (self.ram.r16(s3 + 6) as u32 & *s4) == self.ram.r16(s3 + 8) as u32;
                if matched {
                    if lh(self, s2) == 0 {
                        let v = self.ram.r16(s2).wrapping_add(1);
                        self.ram.w16(s2, v);
                        self.ram.w16(s2 + 6, 0);
                        self.ram.w16(s2 + 4, 0);
                        self.ram.w16(s2 + 2, 0);
                    }
                    let v = self.ram.r16(s2 + 2).wrapping_add(1);
                    self.ram.w16(s2 + 2, v);
                    if (v as i16 as i32) < lh(self, s3) {
                        v0 = self.ram.r16(s2 + 6) as u32;
                        self.f_13eabc_total(s1, s2, v0);
                        return;
                    }
                    let v = self.ram.r16(s2).wrapping_add(1);
                    self.ram.w16(s2, v);
                    self.ram.w16(s2 + 2, 0);
                    self.ram.w16(s2 + 4, 0);
                    continue;
                }
            }
            // 0x13efdc: not matched (the step's wait)
            if lh(self, s2) == 0 {
                return;
            }
            let v = self.ram.r16(s2 + 4).wrapping_add(1);
            self.ram.w16(s2 + 4, v);
            if (v as i16 as i32) >= lh(self, s3 + 2) {
                self.ram.w16(s2, 0);
            }
            v0 = self.ram.r16(s2 + 6) as u32;
            self.f_13eabc_total(s1, s2, v0);
            return;
        }
    }

    /// 0x13f00c: the command's total frames counted, the command dropped past its limit (+8 of the record).
    fn f_13eabc_total(&mut self, s1: u32, s2: u32, v0: u32) {
        let v = (v0 as u16).wrapping_add(1);
        self.ram.w16(s2 + 6, v);
        if (v as i16 as i32) >= self.ram.ri16(s1 + 8) as i32 {
            self.ram.w16(s2, 0);
        }
    }

    /// 0x13eb8c: a command completed (step kind 0): kept as the throw, escape or plain command when allowed.
    fn f_13eabc_done(&mut self, s0: u32, s1: u32, s2: u32, s5: i32) {
        self.ram.w16(s2, 0);
        let human = self.ram.r16(s0 + 0x12) & 0xf0 == 0;
        let v1 = self.ram.r32(s1);
        if v1 & 0x8_0000 != 0 {
            if human {
                return;
            }
        } else if v1 & 0x40 != 0 && human {
            if v1 & 0x80 != 0 {
                return;
            }
            if self.f_13d6a0(s0) == 0 {
                return;
            }
        }
        let a0 = self.ram.r32(s1);
        let other12c = |m: &Machine| m.ram.r32(m.ram.r32(s0 + 0x24) + 0x12c);
        if a0 & 0x80 != 0 {
            if a0 & 0x3000 != 0x3000 {
                if a0 & 0x1000 != 0 && other12c(self) & 0x40_0000 != 0 {
                    return;
                }
                if self.ram.r32(s1) & 0x2000 != 0 && other12c(self) & 0x40_0000 == 0 {
                    return;
                }
            }
            if self.ram.r32(s0 + 0x128) & 0x800 != 0 {
                return;
            }
            if self.ram.r32(s0 + 0x7d8) & 0x8000 != 0 {
                return;
            }
            if (self.ram.ri16(s0 + 0x7e4) as i32) >= s5 {
                return;
            }
            let v = self.ram.r32(s1);
            self.ram.w32(s0 + 0x7d8, v);
            self.f_13eabc_throw(s0, s1, s5);
            return;
        }
        let v1 = self.ram.r32(s1);
        if v1 & 0x100 != 0 {
            if self.ram.r32(s0 + 0x128) & 0x800 == 0 {
                return;
            }
            if self.ram.r32(s0 + 0x7d8) & 0x8000 != 0 {
                return;
            }
            if (self.ram.ri16(s0 + 0x7e4) as i32) >= s5 {
                return;
            }
            self.ram.w32(s0 + 0x7d8, v1);
            self.f_13eabc_throw(s0, s1, s5);
            return;
        }
        let a0 = self.ram.r32(s1);
        if a0 & 0x1_0000 == 0 {
            if self.ram.ri16(s0 + 0x504) < self.ram.ri16(s1 + 4) {
                let v = self.ram.r32(s1);
                self.ram.w32(s0 + 0x500, v);
                let v = self.ram.r16(s1 + 4);
                self.ram.w16(s0 + 0x504, v);
                let v = self.ram.r16(s1 + 6);
                self.ram.w16(s0 + 0x506, v);
            }
            return;
        }
        let v1 = self.ram.r32(s0 + 0x128);
        if v1 & 0x1000 == 0 {
            return;
        }
        let a0v;
        if a0 & 0x2_0000 != 0 {
            if v1 & 0x2800 != 0 {
                return;
            }
            a0v = a0;
        } else {
            let a0 = self.ram.r32(s1);
            if a0 & 0x4_0000 != 0 {
                if self.ram.r64(s0 + 0x128) & 0x8000_2010 != 0x2000 {
                    return;
                }
                a0v = a0;
            } else {
                if self.ram.r32(s0 + 0x128) & 0x800 == 0 {
                    return;
                }
                a0v = self.ram.r32(s1);
            }
        }
        if self.ram.ri16(s0 + 0x7ec) >= self.ram.ri16(s1 + 4) {
            return;
        }
        self.ram.w32(s0 + 0x7e8, a0v);
        let v = self.ram.r16(s1 + 4);
        self.ram.w16(s0 + 0x7ec, v);
        let v = self.ram.r16(s1 + 6);
        self.ram.w16(s0 + 0x7ee, v);
        let f1 = self.ram.rf32(s1 + 0xc);
        self.ram.wf32(s0 + 0x7f0, f1);
        if self.ram.r32(s0 + 0x124) & 0x20 != 0 {
            self.ram.wf32(s0 + 0x7f0, 0.5 * f1);
            return;
        }
        if self.ram.r32(s0 + 0x124) & 0x40 == 0 {
            return;
        }
        let f = self.ram.rf32(s0 + 0x7f0) * 7.0;
        self.ram.wf32(s0 + 0x7f0, f * 0.125);
    }

    /// 0x13ecd4: the throw command record filled from the command.
    fn f_13eabc_throw(&mut self, s0: u32, s1: u32, s5: i32) {
        let v = self.ram.r16(s1 + 4);
        self.ram.w16(s0 + 0x7dc, v);
        let v = self.ram.r16(s1 + 6);
        self.ram.w16(s0 + 0x7de, v);
        let v = self.ram.r32(s1 + 0xc);
        self.ram.w32(s0 + 0x7e0, v);
        self.ram.w16(s0 + 0x7e4, s5 as u16);
    }
}
