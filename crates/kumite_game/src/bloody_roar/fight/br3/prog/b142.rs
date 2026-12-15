//! The PS2 game's code at 0x142000..0x148000, ported (engine addition): see `prog` for the conventions.
//!
//! The camera's look-at helpers (0x1425fc..0x142c78), the fighters' shatter / afterimage tasks (0x143260, 0x143988,
//! 0x143fa8, 0x144374), the light blends (0x144a74, 0x144e9c) and op 29's helpers (0x145014..0x147678).
//!
//! Locals the program keeps on its stack and passes by address live in a small stack of the port's own in the
//! game's memory (`push` / `pop`, above the heap where the game's own stack would be).
//!
//! State: none (the game's memory)

#![allow(clippy::too_many_arguments, clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return)]
// the program's float tests keep their NaN behaviour (a negated `<` is not a `>=`)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use super::super::ram::Ram;
use super::super::Machine;

/// The word holding the port's stack pointer for the program's stack locals (0: not used yet).
const STACK_PTR: u32 = 0x01ff_fff0;
/// The stack's top (it grows down).
const STACK_TOP: u32 = 0x01ff_ff00;

/// `n` bytes (a multiple of 16) of stack for a function's locals: their address.
fn push(ram: &mut Ram, n: u32) -> u32 {
    let mut sp = ram.r32(STACK_PTR);
    if sp == 0 {
        sp = STACK_TOP;
    }
    let sp = sp - n;
    ram.w32(STACK_PTR, sp);
    sp
}

/// The `n` bytes `push` gave back.
fn pop(ram: &mut Ram, n: u32) {
    let sp = ram.r32(STACK_PTR);
    ram.w32(STACK_PTR, sp + n);
}

/// The VU's division: a zero divisor gives the largest float with the quotient's sign.
fn vu_div(n: f32, d: f32) -> f32 {
    if d == 0.0 {
        if (n.is_sign_negative()) != (d.is_sign_negative()) {
            -f32::MAX
        } else {
            f32::MAX
        }
    } else {
        n / d
    }
}

fn vadd(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

fn vsub(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

fn vscale(a: [f32; 4], s: f32) -> [f32; 4] {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s]
}

/// The xyz dot product as the VU sums it ((x + y) + z).
fn vdot(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The xyz length (VSQRT).
fn vlen(a: [f32; 4]) -> f32 {
    vdot(a, a).abs().sqrt()
}

/// The program's normalize macro: xyz scaled by 1 / length (VDIV), w 0.
fn vnorm(a: [f32; 4]) -> [f32; 4] {
    let q = vu_div(1.0, vlen(a));
    [a[0] * q, a[1] * q, a[2] * q, 0.0]
}

/// The program's outer product macro (VOPMULA / VOPMSUB, then w cleared): a x b.
fn vcross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[1] * b[2] - b[1] * a[2], a[2] * b[0] - b[2] * a[0], a[0] * b[1] - b[0] * a[1], 0.0]
}

/// a * t + b * (1 - t) (the program's blend macro).
fn vlerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let u = 1.0 - t;
    [a[0] * t + b[0] * u, a[1] * t + b[1] * u, a[2] * t + b[2] * u, a[3] * t + b[3] * u]
}

/// A double from the program's constant data.
fn dconst(ram: &Ram, a: u32) -> f64 {
    f64::from_bits(ram.r64(a))
}

/// The small-data float at gp - `off`.
fn gpf(ram: &Ram, off: u32) -> f32 {
    ram.rf32(0x0021_3ef0 - off)
}

impl Machine {
    /// 0x1425fc: the camera's side flag: the direction between the two fighters' focus points (0x141c74 of the
    /// fighters at +0x84 / +0x88) crossed with down gives the side vector (kept at +0xa0); bit 0x40 of the flags set
    /// when the eye-to-target direction (+0xb0 - +0xc0) points against it (cleared again when bit 0x80 is set).
    pub(crate) fn f_1425fc(&mut self, a0: u32) {
        let sp = push(&mut self.ram, 0x20);
        let s0 = self.ram.r32(a0 + 0x88);
        let s1 = self.f_141c74(self.ram.r32(a0 + 0x84), sp);
        let v0 = self.f_141c74(s0, sp + 0x10);
        if s1 != 0 || v0 != 0 {
            let up = [0.0, -1.0, 0.0, 1.0];
            let d = vnorm(vsub(self.ram.rv4(sp), self.ram.rv4(sp + 0x10)));
            let side = vnorm(vcross(up, d));
            self.ram.wv4(a0 + 0xa0, side);
            let e = vnorm(vsub(self.ram.rv4(a0 + 0xb0), self.ram.rv4(a0 + 0xc0)));
            let dot = vdot(side, e);
            let f = self.ram.r32(a0);
            self.ram.w32(a0, if 0.0 <= dot { f & 0xffff_ffbf } else { f | 0x40 });
            let f = self.ram.r32(a0);
            if f & 0x80 != 0 {
                self.ram.w32(a0, f & 0xffff_ffbf);
            }
        }
        pop(&mut self.ram, 0x20);
    }

    /// 0x1427f8: a camera mode a1 set: its counter cleared, the colour words at +0x40.. cleared and the four floats
    /// at +0x30.. set to 1.
    pub(crate) fn f_1427f8(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 8, 0);
        self.ram.w32(a0 + 4, a1);
        self.ram.w32(a0 + 0x40, 0);
        self.ram.w32(a0 + 0x44, 0);
        self.ram.w32(a0 + 0x48, 0);
        self.ram.w32(a0 + 0x4c, 0);
        self.ram.wf32(a0 + 0x34, 1.0);
        self.ram.wf32(a0 + 0x30, 1.0);
        self.ram.wf32(a0 + 0x38, 1.0);
        self.ram.wf32(a0 + 0x3c, 1.0);
    }

    /// 0x142830: the camera's step: in the debug mode (0x1f4b70) the pad's button 0x100 toggles the free camera
    /// (flag 0x20), which (or pause state 0xf) runs mode 0's update; otherwise, when not paused, the mode's counter
    /// advances (mode 3 refreshing the side flag first) and the mode's update (0x140cf8, 0x140d78, 0x141064,
    /// 0x141e34) runs.
    pub(crate) fn f_142830(&mut self, a0: u32, a1: u32) {
        let _ = a1;
        if self.ram.ri16(0x001f_4b70) != 0 {
            if self.ram.r16(0x001f_4c7c) & 0x100 != 0 {
                let f = self.ram.r32(a0);
                self.ram.w32(a0, f ^ 0x20);
            }
            if self.ram.ri16(0x001f_4058) == 0xf || self.ram.r32(a0) & 0x20 != 0 {
                self.f_140cf8(a0);
                self.ram.w32(a0 + 8, 0);
                return;
            }
        }
        if self.ram.ri16(0x001f_4058) != 0 {
            return;
        }
        let c = self.ram.r32(a0 + 8);
        let skip = c != 0 && self.ram.r32(a0) & 0x80 == 0;
        if !skip {
            self.ram.w32(a0 + 8, c.wrapping_add(1));
            let m = self.ram.ri32(a0 + 4);
            if m == 3 {
                self.f_1425fc(a0);
            }
            let f = self.ram.r32(a0);
            self.ram.w32(a0, f & 0xffff_ff7f);
        }
        match self.ram.ri32(a0 + 4) {
            0 => self.f_140cf8(a0),
            1 => self.f_140d78(),
            2 => self.f_141064(a0),
            3 => self.f_141e34(a0),
            _ => {}
        }
    }

    /// 0x1429bc: the camera moved toward its target (0x172110 turning by the angle at +0x94 when flag 8, else
    /// 0x17208c at the rate +0x54, 1 when flag 0x10000 or the one-shot flag 0x10); every +0x28 frames the vector at
    /// +0xf0 is damped and copied to 0x1f4540.
    pub(crate) fn f_1429bc(&mut self, a0: u32, a1: u32) {
        log::trace!("br3 camera block {a0:#x} mode {} flags {:#x} eye goal {:?} target goal {:?}", self.ram.ri32(a0 + 4), self.ram.r32(a0), self.ram.rv4(a0 + 0xb0), self.ram.rv4(a0 + 0xc0));
        let mut f12 = self.ram.rf32(a0 + 0x54);
        if self.ram.r32(a0) & 0x10000 != 0 {
            f12 = 1.0;
        }
        let f = self.ram.r32(a0);
        if f & 0x10 != 0 {
            self.ram.w32(a0, f & 0xffff_ffef);
            f12 = 1.0;
        }
        if self.ram.r32(a0) & 8 != 0 {
            let a3 = self.ram.r32(a0 + 0x94);
            let v = self.f_172110(a1, a0 + 0xb0, a0 + 0xc0, a3, f12);
            self.ram.w32(a0 + 0x94, v);
        } else {
            self.f_17208c(a1, a0 + 0xb0, a0 + 0xc0, f12);
        }
        let c = self.ram.r32(a0 + 0x2c);
        if c == 0 {
            let r = self.ram.r32(a0 + 0x28);
            self.ram.w32(a0 + 0x2c, r);
            let k = gpf(&self.ram, 0x7efc);
            let v = vscale(self.ram.rv4(a0 + 0xf0), k);
            self.ram.wv4(a0 + 0xf0, v);
            self.ram.copy(0x001f_4540, a0 + 0xf0, 16);
        } else {
            self.ram.w32(a0 + 0x2c, c.wrapping_sub(1));
        }
    }

    /// 0x142a9c: the camera's debug print (flags, mode, speeds, angle, eye and target).
    pub(crate) fn f_142a9c(&mut self, a0: u32) {
        let _ = a0;
        self.f_10feb0(0x001f_ef48);
        self.f_10feb0(0x001f_ef58);
        let _ = self.f_1ea918(self.ram.rf32(a0 + 0x58));
        let _ = self.f_1ea918(self.ram.rf32(a0 + 0x54));
        let _ = self.f_1ea918(self.ram.ri32(a0 + 0x94) as f32 * f32::from_bits(0x3bb4_0000));
        self.f_10feb0(0x001f_ef78);
        let _ = self.f_1ea918(self.ram.rf32(a0 + 0xb0));
        let _ = self.f_1ea918(self.ram.rf32(a0 + 0xb4));
        let _ = self.f_1ea918(self.ram.rf32(a0 + 0xb8));
        self.f_10feb0(0x001f_efa0);
        let _ = self.f_1ea918(self.ram.rf32(a0 + 0xc0));
        let _ = self.f_1ea918(self.ram.rf32(a0 + 0xc4));
        let _ = self.f_1ea918(self.ram.rf32(a0 + 0xc8));
        self.f_10feb0(0x001f_efb8);
    }

    /// 0x142bbc: a camera shake (mode 2) of strength a0: vertical (a0 / 48, at most 800 / 48) when a1 < 0, else
    /// horizontal (a0 / 3); the shake event (0x400) sent.
    pub(crate) fn f_142bbc(&mut self, a0: u32, a1: u32) {
        let b = 0x001f_4070;
        self.ram.w32(b + 0x1b8, 2);
        if (a1 as i32) < 0 {
            self.ram.w32(b + 0x1bc, 2);
            let a2 = if (a0 as i32) < 0x320 { a0 as i32 } else { 0x320 };
            self.ram.w32(b, 0);
            self.ram.wf32(b + 4, (a2 / 0x30) as f32);
            self.ram.w32(b + 8, 0);
            self.ram.w32(b + 0xc, 0);
        } else {
            self.ram.w32(b + 0x1bc, 1);
            self.ram.wf32(b, ((a0 as i32) / 3) as f32);
            self.ram.w32(b + 4, 0);
            self.ram.w32(b + 8, 0);
            self.ram.w32(b + 0xc, 0);
        }
        self.f_124d2c(0x400);
    }

    /// 0x142c78: the matrix a0 of a fighter's bone (fighter a1's bone a2, the partner at a1+0x24's bone a3): both
    /// negative gives the identity at height 0x145984; both bones gives a frame at their midpoint looking from one to
    /// the other; one bone gives that bone's matrix (a4 != 0) or the root's turned with the bone's position (a4 == 0),
    /// mirrored when the fighter's flag 4 is set; with a4 != 0 a near-level matrix is rebuilt upright.
    pub(crate) fn f_142c78(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let s0 = a0;
        let s2 = a1;
        let s3 = a3;
        let s6 = a4;
        let mut s4: i32 = -1;
        let mut s5: i32 = -1;
        if (a2 as i32) < 0 && (s3 as i32) < 0 {
            self.ram.wv4(s0 + 0x30, [0.0, 0.0, 0.0, 1.0]);
            self.ram.wv4(s0 + 0x20, [0.0, 0.0, 1.0, 0.0]);
            self.ram.wv4(s0 + 0x10, [0.0, 1.0, 0.0, 0.0]);
            self.ram.wv4(s0, [1.0, 0.0, 0.0, 0.0]);
            let y = self.f_145984();
            self.ram.wf32(s0 + 0x34, y);
            return;
        }
        let s1 = self.ram.r32(s2.wrapping_add(0x24));
        if s2 != 0 && (a2 as i32) >= 0 {
            s4 = self.f_16e40c(self.ram.r32(s2 + 0x110), a2) as i32;
        }
        if s1 != 0 && (s3 as i32) >= 0 {
            s5 = self.f_16e40c(self.ram.r32(s1 + 0x110), s3) as i32;
        }
        // whether the near-level rebuild follows (0x142fe4) or only the mirror (0x142f80)
        let full;
        if s4 >= 0 {
            if s5 >= 0 {
                let a3m = self.ram.r32(self.ram.r32(s2 + 0x110) + 0x1c);
                let p1 = a3m.wrapping_add((s4 as u32) << 6).wrapping_add(0x30);
                let a2m = self.ram.r32(self.ram.r32(s1 + 0x110) + 0x1c);
                let p2 = a2m.wrapping_add((s5 as u32) << 6).wrapping_add(0x30);
                let v1 = self.ram.rv4(p1);
                let v2 = self.ram.rv4(p2);
                self.ram.wv4(s0 + 0x30, vlerp(v1, v2, 0.5));
                let d = vsub(v2, v1);
                self.ram.wv4(s0, d);
                let d = vnorm(self.ram.rv4(s0));
                self.ram.wv4(s0, d);
                self.ram.wv4(s0 + 0x10, [0.0, 1.0, 0.0, 1.0]);
                let c = vnorm(vcross(self.ram.rv4(s0), self.ram.rv4(s0 + 0x10)));
                self.ram.wv4(s0 + 0x20, c);
                let r = vnorm(vcross(self.ram.rv4(s0 + 0x10), self.ram.rv4(s0 + 0x20)));
                self.ram.wv4(s0, r);
                return;
            }
            let v1 = self.ram.r32(s2 + 0x110);
            if s6 != 0 {
                let m = self.ram.r32(v1 + 0x1c).wrapping_add((s4 as u32) << 6);
                self.ram.copy(s0, m, 64);
                full = true;
            } else {
                let m = self.ram.r32(v1 + 0x1c);
                self.ram.copy(s0, m, 64);
                self.ram.copy(s0 + 0x30, m.wrapping_add((s4 as u32) << 6).wrapping_add(0x30), 16);
                full = false;
            }
            let fl = self.ram.r32(self.ram.r32(s2 + 0x114));
            if fl & 4 != 0 {
                let v = vscale(self.ram.rv4(s0), -1.0);
                self.ram.wv4(s0, v);
            }
        } else {
            let v1 = self.ram.r32(s1 + 0x110);
            if s6 != 0 {
                let m = self.ram.r32(v1 + 0x1c).wrapping_add((s5 as u32) << 6);
                self.ram.copy(s0, m, 64);
                full = true;
            } else {
                let m = self.ram.r32(v1 + 0x1c);
                self.ram.copy(s0, m, 64);
                self.ram.copy(s0 + 0x30, m.wrapping_add((s5 as u32) << 6).wrapping_add(0x30), 16);
                full = false;
            }
            let fl = self.ram.r32(self.ram.r32(s1 + 0x114));
            if fl & 4 != 0 {
                let v = vscale(self.ram.rv4(s0), -1.0);
                self.ram.wv4(s0, v);
            }
        }
        if !full || s6 == 0 {
            return;
        }
        let mut f1 = self.ram.rf32(s0 + 0x14);
        if f1 < 0.0 {
            f1 = -f1;
        }
        if gpf(&self.ram, 0x7ef8) < f1 {
            return;
        }
        self.ram.wv4(s0 + 0x10, [0.0, 1.0, 0.0, 0.0]);
        let mut f1 = self.ram.rf32(s0 + 4);
        if f1 < self.ram.rf32(s0 + 0x10) {
            f1 = -f1;
        }
        // path x: the forward row rebuilt from up x side first; path y: the side row from forward x up first
        let path_x = if gpf(&self.ram, 0x7ef4) < f1 {
            true
        } else {
            let f1 = self.ram.rf32(s0 + 4);
            if f1 < 0.0 {
                -f1 < gpf(&self.ram, 0x7ef0)
            } else {
                f1 < gpf(&self.ram, 0x7eec)
            }
        };
        if path_x {
            let r = vnorm(vcross(self.ram.rv4(s0 + 0x10), self.ram.rv4(s0 + 0x20)));
            self.ram.wv4(s0, r);
            let c = vnorm(vcross(self.ram.rv4(s0), self.ram.rv4(s0 + 0x10)));
            self.ram.wv4(s0 + 0x20, c);
        } else {
            let c = vnorm(vcross(self.ram.rv4(s0), self.ram.rv4(s0 + 0x10)));
            self.ram.wv4(s0 + 0x20, c);
            let r = vnorm(vcross(self.ram.rv4(s0 + 0x10), self.ram.rv4(s0 + 0x20)));
            self.ram.wv4(s0, r);
        }
    }

    /// 0x143260: the shatter effect of a fighter (a0) for the hit record a1 at strength a2: a copy of the fighter's
    /// model (0x17290c's set, an object flagged 0x100) posed at the hit bone's matrix, and a task (0x143988, 600
    /// frames) whose per-part physics record (0x804, radius 40) gets a random push away from the hit point (by
    /// strength: 0..1 light, 2..3 heavy), a lift falling with the distance and random spins.
    pub(crate) fn f_143260(&mut self, a0: u32, a1: u32, a2: u32) {
        let s0 = a0;
        let s1 = a1;
        let s7 = a2 as i32;
        let set = self.ram.r32(s0.wrapping_add((self.ram.ri16(s1 + 0x16) as i32 as u32) << 2).wrapping_add(0x40));
        let s2 = self.f_17290c(set, 0xffff_ffff);
        if s2 == 0 {
            return;
        }
        let n = self.ram.r32(s0 + 0x78);
        self.ram.w32(s0 + 0x78, n.wrapping_add(1));
        let s3 = self.f_1248ac(0xc, 0x0014_3988, 0xe80);
        self.ram.w32(s3, 0);
        self.ram.w32(s3 + 4, 0);
        self.ram.w32(s3 + 0x14, 0);
        self.ram.w32(s3 + 0x10, 600);
        self.ram.w32(s3 + 0x18, s0);
        let obj = self.f_16df58(s2, 0);
        self.ram.w32(s3 + 0x1c, obj);
        let v1 = self.ram.r32(obj + 0x10);
        let f = self.ram.r32(v1);
        self.ram.w32(v1, f | 0x100);
        let f = self.ram.r32(s1);
        self.ram.w32(s3 + 8, f);
        self.ram.w32(s3 + 0x20, s1);
        let s4 = if self.ram.r32(s1) & 0x10 != 0 { self.ram.r32(s0 + 0x38) } else { self.ram.r32(s0 + 0x30) };
        let bone = self.f_16e40c(s4, self.ram.ri16(s1 + 0xc) as i32 as u32);
        let parts = self.ram.r32(self.ram.r32(self.ram.r32(self.ram.r32(s3 + 0x1c) + 0x10) + 0x1c) + 0x2c);
        self.ram.w32(s3 + 0xc, parts);
        // This is fresh task storage, but the pool reuses bytes from freed objects.
        // Initialize the embedded shape group's link before its first insertion.
        self.ram.w32(s3 + 0x34, 0);
        self.f_1260b0(s3 + 0x30, 0x001f_50a8);
        self.f_126100(s3 + 0x30, 0x001f_50a8);
        self.ram.w32(s3 + 0x60, 0x2004);
        self.ram.w32(s3 + 0x64, 0x20);
        self.ram.w32(s3 + 0x6c, s3 + 0x70);
        self.f_125e60(s3 + 0x30, 2);
        let m = (bone << 6).wrapping_add(self.ram.r32(s4 + 0x1c));
        let hit = self.ram.rv4(m + 0x30);
        let obj = self.ram.r32(s3 + 0x1c);
        self.ram.copy(obj + 0x30, m, 64);
        self.f_16eb68(obj);
        let mut k: u32 = 0; // s4: the part's slot
        let mut i: u32 = 0; // s5: the bone
        if (self.ram.ri32(s3 + 0xc)) <= 0 {
            return;
        }
        let f23 = 3.0f32;
        let f21 = f32::from_bits(0x3000_0000);
        let f22 = 2.0f32;
        loop {
            let a0r = self.ram.r32(self.ram.r32(self.ram.r32(s3 + 0x1c) + 0x10) + 0x1c);
            let idx = self.ram.ri16(self.ram.r32(a0r + 0x28).wrapping_add(i << 1)) as i32;
            if idx >= 0 {
                let a2r = (idx as u32).wrapping_mul(0x90).wrapping_add(self.ram.r32(a0r + 0x18));
                if i != 0 && self.ram.r32(a2r + 8) == 0 {
                    self.ram.w32(s3 + 0x874 + (k << 2), 0);
                    let rec = (k << 6).wrapping_add(self.ram.r32(s3 + 0x6c));
                    let bm = (self.ram.r32(a2r + 4) << 6).wrapping_add(self.ram.r32(self.ram.r32(s3 + 0x1c) + 0x1c));
                    self.ram.w32(rec, 0x804);
                    if bm != 0 {
                        self.ram.w32(rec + 4, bm);
                    }
                    self.ram.w32(rec + 0x20, 0);
                    self.ram.w32(rec + 0x24, 0);
                    self.ram.w32(rec + 0x28, 0);
                    self.ram.wf32(rec + 0x2c, 40.0);
                    let pm = (self.ram.r32(a2r + 4) << 6).wrapping_add(self.ram.r32(self.ram.r32(s3 + 0x1c) + 0x1c)).wrapping_add(0x30);
                    let d = vsub(self.ram.rv4(pm), hit);
                    let mut f20 = vlen(d);
                    let v = s3 + (k << 4);
                    self.ram.w32(v + 0xc80, 0);
                    self.ram.w32(v + 0xc84, 0);
                    self.ram.w32(v + 0xc88, 0);
                    self.ram.w32(v + 0xc8c, 0);
                    if (f20 as f64) > 400.0 {
                        f20 = 300.0;
                    }
                    let scale = f64::from_bits(0x3e00_0000_0000_0000);
                    if (0..4).contains(&s7) {
                        let (rx, x0, ry, yk, y0, zk) = if s7 < 2 { (6.0, -3.0, 3.0, 0x001f_f138, -8.0, 0x001f_f140) } else { (10.0, -5.0, 5.0, 0x001f_f148, -10.0, 0x001f_f150) };
                        let r = self.f_1ebc38() as i32 as f64;
                        self.ram.wf32(v + 0xc80, (r * rx * scale + x0) as f32);
                        let r = self.f_1ebc38() as i32 as f64;
                        let base = f20 as f64 * dconst(&self.ram, yk);
                        let t = (r * ry * scale + y0) as f32;
                        self.ram.wf32(v + 0xc84, (base + t as f64) as f32);
                        let r = self.f_1ebc38() as i32 as f64;
                        let base = f20 as f64 * dconst(&self.ram, zk);
                        let rz = if s7 < 2 { 15.0 } else { dconst(&self.ram, 0x001f_f158) };
                        let t = (r * rz * scale + 5.0) as f32;
                        self.ram.wf32(v + 0xc88, (base + t as f64) as f32);
                    }
                    let lift = (dconst(&self.ram, 0x001f_f160) - f20 as f64) * dconst(&self.ram, 0x001f_f168) + 0.5;
                    self.ram.wf32(s3 + 0x8f4 + (k << 2), lift as f32);
                    let r = self.f_1ebc38() as i32 as f32;
                    self.ram.wf32(s3 + 0x974 + (k << 2), r * f23 * f21 + f22);
                    let r = self.f_1ebc38() as i32 as f32;
                    self.ram.wf32(s3 + 0x9f4 + (k << 2), r * f23 * f21 + f22);
                    if self.f_1ebc38() & 1 != 0 {
                        let a = s3 + 0x974 + (k << 2);
                        let x = self.ram.rf32(a);
                        self.ram.wf32(a, -x);
                    }
                    if self.f_1ebc38() & 1 != 0 {
                        let a = s3 + 0x9f4 + (k << 2);
                        let x = self.ram.rf32(a);
                        self.ram.wf32(a, -x);
                    }
                    k += 1;
                }
            }
            i += 1;
            if (i as i32) >= self.ram.ri32(s3 + 0xc) {
                return;
            }
        }
    }

    /// 0x143988: the shatter task's update (a0 its data, a1 the message): message bit 1, or 0x800 while the camera's
    /// event is idle (0x1f421c 0, 0x1f4220 0x1000), ends it; each frame the parts fly (gravity, bounces off the floor
    /// through the collision 0x126fd8 / 0x12698c, the first bounce's sound), spin and fade, then the model is drawn;
    /// state 0xf0 / 0xf1 frees the model and the task.
    pub(crate) fn f_143988(&mut self, a0: u32, a1: u32) -> u32 {
        let s0 = a0;
        if a1 != 0 {
            if a1 & 1 == 0 {
                if a1 & 0x800 == 0 {
                    return 0;
                }
                if self.ram.r32(0x001f_421c) != 0 {
                    return 0;
                }
                if self.ram.r32(0x001f_4220) != 0x1000 {
                    return 0;
                }
            }
            self.ram.w32(s0, 0xf0);
            return 1;
        }
        let st = self.ram.ri32(s0);
        match st {
            1 => {}
            0 => {
                let v = self.ram.r32(s0);
                self.ram.w32(s0, v.wrapping_add(1));
            }
            0xf0 | 0xf1 => {
                if st == 0xf0 {
                    self.ram.w32(s0, 0xf1);
                }
                let obj = self.ram.r32(s0 + 0x1c);
                if obj != 0 {
                    self.f_16e24c(obj);
                    let p = self.ram.r32(self.ram.r32(s0 + 0x1c) + 0x10);
                    let f = self.ram.r32(p);
                    self.ram.w32(p, f & 0xffff_feff);
                }
                let owner = self.ram.r32(s0 + 0x18);
                let n = self.ram.r32(owner + 0x78);
                self.ram.w32(owner + 0x78, n.wrapping_sub(1));
                self.f_1254ac(s0);
                return 0;
            }
            _ => return 0,
        }
        let frames = if self.ram.ri16(0x001f_4058) != 0 {
            self.ram.r32(s0 + 0x14)
        } else {
            let t = self.ram.ri32(s0 + 0x10).wrapping_sub(1);
            self.ram.wi32(s0 + 0x10, t);
            if t <= 0 {
                self.ram.w32(s0, 0xf0);
            }
            let mut s3: u32 = 0;
            let mut s6: u32 = 0;
            let mut s5 = false;
            if self.ram.ri32(s0 + 0xc) > 0 {
                let sp = push(&mut self.ram, 0x60);
                let fp = s0 + 0x874;
                loop {
                    let a1r = self.ram.r32(s0 + 0x1c);
                    let a0r = self.ram.r32(self.ram.r32(a1r + 0x10) + 0x1c);
                    let idx = self.ram.ri16(self.ram.r32(a0r + 0x28).wrapping_add(s6 << 1)) as i32;
                    if idx >= 0 {
                        let s1 = (idx as u32).wrapping_mul(0x90).wrapping_add(self.ram.r32(a0r + 0x18));
                        let s4 = self.ram.r32(s1 + 4).wrapping_mul(0xb0).wrapping_add(self.ram.r32(a1r + 0x14));
                        if s6 != 0 && self.ram.r32(s1 + 8) == 0 {
                            let s2 = ((self.ram.ri16(s1 + 0xe) as i32 as u32) << 7).wrapping_add(self.ram.r32(a0r + 8));
                            let h = self.ram.r16(s2);
                            self.ram.w16(s2, h & 0xfffd);
                            let mode = if self.ram.r32(s0 + 8) & 4 != 0 { 2 } else { 4 };
                            let hitv = self.f_126fd8(s0 + 0x30, s3, mode, 0, 0x001f_50a8);
                            if hitv == 0 {
                                s5 = true;
                            } else {
                                self.f_12698c(0x001f_50a8);
                                let m = (self.ram.r32(s1 + 4) << 6).wrapping_add(self.ram.r32(self.ram.r32(s0 + 0x1c) + 0x1c));
                                // the bone matrix's inverse (rotation transposed, translation turned back)
                                let r0 = self.ram.rv4(m);
                                let r1 = self.ram.rv4(m + 0x10);
                                let r2 = self.ram.rv4(m + 0x20);
                                let r3 = self.ram.rv4(m + 0x30);
                                let c0 = [r0[0], r1[0], r2[0], 0.0];
                                let c1 = [r0[1], r1[1], r2[1], 0.0];
                                let c2 = [r0[2], r1[2], r2[2], 0.0];
                                let tx = c0[0] * r3[0] + c1[0] * r3[1] + c2[0] * r3[2];
                                let ty = c0[1] * r3[0] + c1[1] * r3[1] + c2[1] * r3[2];
                                let tz = c0[2] * r3[0] + c1[2] * r3[1] + c2[2] * r3[2];
                                let t = [0.0 - tx, 0.0 - ty, 0.0 - tz, r3[3]];
                                self.ram.wv4(sp, c0);
                                self.ram.wv4(sp + 0x10, c1);
                                self.ram.wv4(sp + 0x20, c2);
                                self.ram.wv4(sp + 0x30, t);
                                let g = self.ram.rv4(0x001f_4070);
                                self.ram.wv4(sp + 0x50, vnorm(g));
                                let xf = |v: [f32; 4]| {
                                    [
                                        c0[0] * v[0] + c1[0] * v[1] + c2[0] * v[2],
                                        c0[1] * v[0] + c1[1] * v[1] + c2[1] * v[2],
                                        c0[2] * v[0] + c1[2] * v[1] + c2[2] * v[2],
                                        c0[3] * v[0] + c1[3] * v[1] + c2[3] * v[2],
                                    ]
                                };
                                self.ram.wv4(sp + 0x40, xf(g));
                                let n = xf(self.ram.rv4(sp + 0x50));
                                self.ram.wv4(sp + 0x50, n);
                                self.ram.w32(sp + 0x5c, 0);
                                let k = gpf(&self.ram, 0x7ee8);
                                self.f_121308(s0 + 0xc80 + (s3 << 4), sp + 0x50, k);
                                self.ram.w32(sp + 0x4c, 0);
                                let v = vadd(self.ram.rv4(s4 + 0x50), self.ram.rv4(sp + 0x40));
                                self.ram.wv4(s4 + 0x50, v);
                                if self.ram.rf32(sp + 0x54) < gpf(&self.ram, 0x7ee4) {
                                    if s3 == 0 {
                                        let snd = self.ram.ri16(self.ram.r32(s0 + 0x20) + 0x18) as i32 + 3;
                                        self.f_1c5128(0x300, snd as u32);
                                    }
                                    let c = self.ram.ri32(fp + (s3 << 2)).wrapping_add(1);
                                    self.ram.wi32(fp + (s3 << 2), c);
                                    if c <= 3 {
                                        s5 = true;
                                    }
                                }
                                for o in [0x974, 0x9f4] {
                                    let a = s0 + o + (s3 << 2);
                                    let x = self.ram.rf32(a);
                                    self.ram.wf32(a, -x);
                                }
                                if self.ram.ri32(s0 + 0x10) >= 0x3d {
                                    self.ram.w32(s0 + 0x10, 0x3c);
                                }
                            }
                            let c = self.ram.ri32(fp + (s3 << 2));
                            if c != 0 && (c >= 4 || self.ram.r32(s0 + 0x14) & 1 != 0) {
                                let h = self.ram.r16(s2);
                                self.ram.w16(s2, h | 2);
                            }
                            let x = self.ram.rf32(s4 + 0x7c) + self.ram.rf32(s0 + 0x974 + (s3 << 2));
                            self.ram.wf32(s4 + 0x7c, x);
                            let v = s0 + (s3 << 4);
                            let y = self.ram.rf32(v + 0xc84) + self.ram.rf32(s0 + 0x8f4 + (s3 << 2));
                            self.ram.wf32(v + 0xc84, y);
                            let p = vadd(self.ram.rv4(s4 + 0x50), self.ram.rv4(v + 0xc80));
                            self.ram.wv4(s4 + 0x50, p);
                            let k = gpf(&self.ram, 0x7ee0);
                            let d = vscale(self.ram.rv4(v + 0xc80), k);
                            self.ram.wv4(v + 0xc80, d);
                            s3 += 1;
                        }
                    }
                    s6 += 1;
                    if (s6 as i32) >= self.ram.ri32(s0 + 0xc) {
                        break;
                    }
                }
                pop(&mut self.ram, 0x60);
            }
            if !s5 {
                self.ram.w32(s0, 0xf0);
            }
            let n = self.ram.r32(s0 + 0x14);
            self.ram.w32(s0 + 0x14, n.wrapping_add(1));
            self.ram.r32(s0 + 0x14)
        };
        if frames != 0 {
            self.f_11176c(0, 5);
            self.f_111e68(0x11, 7, 0, 0);
            self.f_11c2d8();
            self.f_170688(self.ram.r32(s0 + 0x1c));
            self.f_16eb68(self.ram.r32(s0 + 0x1c));
        }
        0
    }

    /// 0x143ef0: the shatter's parts put back: each part's hidden bit cleared, its offset, spin and roll reset.
    pub(crate) fn f_143ef0(&mut self, a0: u32) {
        if self.ram.ri32(a0 + 0xc) <= 0 {
            return;
        }
        let mut t0: u32 = 0;
        loop {
            let a2 = self.ram.r32(a0 + 0x1c);
            let a3 = self.ram.r32(self.ram.r32(a2 + 0x10) + 0x1c);
            let idx = self.ram.ri16(self.ram.r32(a3 + 0x28).wrapping_add(t0 << 1)) as i32;
            if idx >= 0 {
                let a1 = (idx as u32).wrapping_mul(0x90).wrapping_add(self.ram.r32(a3 + 0x18));
                let p = self.ram.r32(a1 + 4).wrapping_mul(0xb0).wrapping_add(self.ram.r32(a2 + 0x14));
                if t0 != 0 && self.ram.r32(a1 + 8) == 0 {
                    let h = ((self.ram.ri16(a1 + 0x9e) as i32 as u32) << 7).wrapping_add(self.ram.r32(a3 + 8));
                    let v = self.ram.r16(h);
                    self.ram.w16(h, v & 0xfffd);
                    self.ram.w32(p + 0x50, 0);
                    self.ram.w32(p + 0x54, 0);
                    self.ram.w32(p + 0x58, 0);
                    self.ram.wf32(p + 0x5c, 1.0);
                    self.ram.w32(p + 0x7c, 0);
                    self.ram.w32(p + 0x12c, 0);
                }
            }
            t0 += 1;
            if (t0 as i32) >= self.ram.ri32(a0 + 0xc) {
                break;
            }
        }
    }

    /// 0x143fa8: the burst effect of fighter a0's model object a1 from the point a2: when its task (0x144374)
    /// already runs, the fighter's drawing is turned back on and the task restarted (480 frames); else a new task
    /// whose parts get a push away from the point (capped at 400), lift and random spins.
    pub(crate) fn f_143fa8(&mut self, a0: u32, a1: u32, a2: u32) {
        let s6 = a2;
        let s2 = self.f_1251f0(0x0014_4374);
        if s2 != 0 {
            let p = self.ram.r32(s2 + 0x18);
            let f = self.ram.r32(p);
            self.ram.w32(p, f & 0xffff_feff);
            self.ram.w32(s2 + 0x10, 0x1e0);
            return;
        }
        let s2 = self.f_1248ac(0xc, 0x0014_4374, 0xe80);
        self.ram.w32(s2, 0);
        self.ram.w32(s2 + 4, 1);
        self.ram.w32(s2 + 0x14, 0);
        self.ram.w32(s2 + 0x10, 0x1e0);
        self.ram.w32(s2 + 0x18, a0);
        self.ram.w32(s2 + 0x1c, a1);
        let parts = self.ram.r32(self.ram.r32(self.ram.r32(a1 + 0x10) + 0x1c) + 0x2c);
        self.ram.w32(s2 + 0xc, parts);
        // This is fresh task storage, but the pool reuses bytes from freed objects.
        // Initialize the embedded shape group's link before its first insertion.
        self.ram.w32(s2 + 0x34, 0);
        self.f_1260b0(s2 + 0x30, 0x001f_50a8);
        self.f_126100(s2 + 0x30, 0x001f_50a8);
        self.ram.w32(s2 + 0x60, 0x2004);
        self.ram.w32(s2 + 0x64, 0x20);
        self.ram.w32(s2 + 0x6c, s2 + 0x70);
        self.f_125e60(s2 + 0x30, 2);
        self.f_143ef0(s2);
        let mut s3: u32 = 0;
        let mut s4: u32 = 0;
        if self.ram.ri32(s2 + 0xc) <= 0 {
            return;
        }
        let f24 = 1.0f32;
        let f23 = gpf(&self.ram, 0x7edc);
        let f22 = f32::from_bits(0x3000_0000);
        let f21 = gpf(&self.ram, 0x7ed8);
        let s5 = s2 + 0x9f4;
        loop {
            let a1r = self.ram.r32(s2 + 0x1c);
            let a0r = self.ram.r32(self.ram.r32(a1r + 0x10) + 0x1c);
            let idx = self.ram.ri16(self.ram.r32(a0r + 0x28).wrapping_add(s4 << 1)) as i32;
            if idx >= 0 {
                let a2r = (idx as u32).wrapping_mul(0x90).wrapping_add(self.ram.r32(a0r + 0x18));
                let s1 = self.ram.r32(a2r + 4).wrapping_mul(0xb0).wrapping_add(self.ram.r32(a1r + 0x14));
                if s4 != 0 && self.ram.r32(a2r + 8) == 0 {
                    self.ram.w32(s2 + 0x874 + (s3 << 2), 0);
                    let rec = (s3 << 6).wrapping_add(self.ram.r32(s2 + 0x6c));
                    let bm = (self.ram.r32(a2r + 4) << 6).wrapping_add(self.ram.r32(self.ram.r32(s2 + 0x1c) + 0x1c));
                    self.ram.w32(rec, 0x804);
                    if bm != 0 {
                        self.ram.w32(rec + 4, bm);
                    }
                    self.ram.w32(rec + 0x20, 0);
                    self.ram.w32(rec + 0x24, 0);
                    self.ram.w32(rec + 0x28, 0);
                    self.ram.wf32(rec + 0x2c, 20.0);
                    let pm = (self.ram.r32(a2r + 4) << 6).wrapping_add(self.ram.r32(self.ram.r32(s2 + 0x1c) + 0x1c)).wrapping_add(0x30);
                    let mut d = vsub(self.ram.rv4(pm), self.ram.rv4(s6));
                    d[1] = 0.0;
                    let mut f20 = vlen(d);
                    let d = vscale(d, gpf(&self.ram, 0x7ed4));
                    self.ram.wv4(s2 + 0xc80 + (s3 << 4), d);
                    if (f20 as f64) > 400.0 {
                        f20 = 400.0;
                    }
                    let y = f20 as f64 * dconst(&self.ram, 0x001f_f170);
                    self.ram.wf32(s2 + 0xc84 + (s3 << 4), y as f32);
                    self.ram.wf32(s2 + 0x8f4 + (s3 << 2), f24);
                    self.ram.w32(s1 + 0x50, 0);
                    self.ram.w32(s1 + 0x54, 0);
                    self.ram.w32(s1 + 0x58, 0);
                    self.ram.wf32(s1 + 0x5c, f24);
                    self.ram.w32(s1 + 0x7c, 0);
                    let r = self.f_1ebc38() as i32 as f32;
                    let a = s2 + 0x974 + (s3 << 2);
                    self.ram.wf32(a, r * f23 * f22 + f21);
                    let r = self.f_1ebc38() as i32 as f32;
                    self.ram.wf32(s5 + (s3 << 2), r * f23 * f22 + f21);
                    if self.f_1ebc38() & 1 != 0 {
                        let x = self.ram.rf32(a);
                        self.ram.wf32(a, -x);
                    }
                    if self.f_1ebc38() & 1 != 0 {
                        let b = s5 + (s3 << 2);
                        let x = self.ram.rf32(b);
                        self.ram.wf32(b, -x);
                    }
                    s3 += 1;
                }
            }
            s4 += 1;
            if (s4 as i32) >= self.ram.ri32(s2 + 0xc) {
                return;
            }
        }
    }

    /// 0x144374: the burst task's update (a0 its data, a1 the message): message bit 1, or 0x800 while the camera's
    /// event is idle, puts the parts back and ends it; each frame the parts fly while the fighter is hidden (flag
    /// 0x10: bouncing through the collision, first bounce's sound, a camera shake), else they settle (spins halved
    /// and reversed past 3), then the model is drawn from its rest pose; state 0xf0 puts the parts back and ends.
    pub(crate) fn f_144374(&mut self, a0: u32, a1: u32) -> u32 {
        let s1 = a0;
        if a1 != 0 {
            if a1 & 1 == 0 {
                if a1 & 0x800 == 0 {
                    return 0;
                }
                if self.ram.r32(0x001f_421c) != 0 {
                    return 0;
                }
                if self.ram.r32(0x001f_4220) != 0x1000 {
                    return 0;
                }
                self.f_143ef0(s1);
            }
            self.ram.w32(s1, 0xf0);
            return 1;
        }
        let st = self.ram.ri32(s1);
        match st {
            1 => {}
            0 => {
                let v = self.ram.r32(s1);
                self.ram.w32(s1, v.wrapping_add(1));
            }
            0xf0 => {
                self.f_143ef0(s1);
                self.ram.w32(0x001f_4228, 9);
                self.ram.wf32(0x001f_4248, 1.0);
                self.f_124d2c(0x400);
                self.ram.w32(s1, 0xf1);
                self.f_1254ac(s1);
                return 0;
            }
            0xf1 => {
                self.f_1254ac(s1);
                return 0;
            }
            _ => return 0,
        }
        if self.ram.ri16(0x001f_4058) == 0 {
            let t = self.ram.ri32(s1 + 0x10).wrapping_sub(1);
            self.ram.wi32(s1 + 0x10, t);
            if t <= 0 {
                self.ram.w32(s1, 0xf0);
                let p = self.ram.r32(s1 + 0x18);
                let f = self.ram.r32(p);
                self.ram.w32(p, f | 0x100);
            }
            if self.ram.r32(self.ram.r32(s1 + 0x18)) & 0x10 != 0 {
                self.ram.w32(0x001f_4228, 9);
                self.ram.wf32(0x001f_4248, 2.0);
                self.f_124d2c(0x400);
            }
            let mut s3: u32 = 0;
            let mut s7: u32 = 0;
            let mut s4 = false;
            if self.ram.ri32(s1 + 0xc) > 0 {
                let fp = s1 + 0x874;
                let s6 = s1 + 0x974;
                let s5 = s1 + 0x9f4;
                let f21 = 0.5f32;
                let f20 = 3.0f32;
                loop {
                    let a2r = self.ram.r32(s1 + 0x1c);
                    let a1r = self.ram.r32(self.ram.r32(a2r + 0x10) + 0x1c);
                    let idx = self.ram.ri16(self.ram.r32(a1r + 0x28).wrapping_add(s7 << 1)) as i32;
                    if idx >= 0 {
                        let a0r = (idx as u32).wrapping_mul(0x90).wrapping_add(self.ram.r32(a1r + 0x18));
                        let s0 = self.ram.r32(a0r + 4).wrapping_mul(0xb0).wrapping_add(self.ram.r32(a2r + 0x14));
                        if s7 != 0 && self.ram.r32(a0r + 8) == 0 {
                            let s2 = ((self.ram.ri16(a0r + 0x9e) as i32 as u32) << 7).wrapping_add(self.ram.r32(a1r + 8));
                            let h = self.ram.r16(s2);
                            self.ram.w16(s2, h & 0xfffd);
                            let k4 = s3 << 2;
                            if self.ram.r32(self.ram.r32(s1 + 0x18)) & 0x10 != 0 {
                                let hitv = self.f_126fd8(s1 + 0x30, s3, 4, 0, 0x001f_50a8);
                                if hitv == 0 {
                                    s4 = true;
                                } else {
                                    if s3 == 0 {
                                        self.f_1c5128(0x300, 0x408);
                                    }
                                    let c = self.ram.ri32(fp + k4).wrapping_add(1);
                                    self.ram.wi32(fp + k4, c);
                                    if c <= 2 {
                                        s4 = true;
                                    }
                                    self.f_12698c(0x001f_50a8);
                                    let v = vadd(self.ram.rv4(s0 + 0x50), self.ram.rv4(0x001f_4070));
                                    self.ram.wv4(s0 + 0x50, v);
                                    let a = s1 + (s3 << 4) + 0xc84;
                                    let y = -self.ram.rf32(a) * gpf(&self.ram, 0x7ed0);
                                    self.ram.wf32(a, y);
                                    let x = self.ram.rf32(s6 + k4);
                                    self.ram.wf32(s6 + k4, -x);
                                    let x = self.ram.rf32(s5 + k4);
                                    self.ram.wf32(s5 + k4, -x);
                                    if self.ram.ri32(s1 + 0x10) >= 0x3d {
                                        self.ram.w32(s1 + 0x10, 0x3c);
                                    }
                                }
                                if self.ram.r32(fp + k4) != 0 && self.ram.r32(s1 + 0x14) & 1 != 0 {
                                    let h = self.ram.r16(s2);
                                    self.ram.w16(s2, h | 2);
                                }
                                let x = self.ram.rf32(s0 + 0x7c) + self.ram.rf32(s6 + k4);
                                self.ram.wf32(s0 + 0x7c, x);
                                let x = self.ram.rf32(s0 + 0x12c) + self.ram.rf32(s5 + k4);
                                self.ram.wf32(s0 + 0x12c, x);
                                let v = s1 + (s3 << 4);
                                let y = self.ram.rf32(v + 0xc84) + self.ram.rf32(s1 + 0x8f4 + k4);
                                self.ram.wf32(v + 0xc84, y);
                                let p = vadd(self.ram.rv4(s0 + 0x50), self.ram.rv4(v + 0xc80));
                                self.ram.wv4(s0 + 0x50, p);
                                s3 += 1;
                            } else {
                                let f2 = self.ram.rf32(s6 + k4) * f21 + self.ram.rf32(s0 + 0x7c);
                                self.ram.wf32(s0 + 0x7c, f2);
                                let r = self.ram.rf32(s5 + k4) * f21 + self.ram.rf32(s0 + 0x12c);
                                self.ram.wf32(s0 + 0x12c, r);
                                s4 = true;
                                let flip = if f2 < 0.0 { f20 < -f2 } else { f20 < self.ram.rf32(s0 + 0x7c) };
                                if flip {
                                    let x = self.ram.rf32(s6 + k4);
                                    self.ram.wf32(s6 + k4, -x);
                                }
                                let f1 = self.ram.rf32(s0 + 0x12c);
                                let flip = if f1 < 0.0 { f20 < -f1 } else { f20 < self.ram.rf32(s0 + 0x12c) };
                                if flip {
                                    let x = self.ram.rf32(s5 + k4);
                                    self.ram.wf32(s5 + k4, -x);
                                }
                                s3 += 1;
                            }
                        }
                    }
                    s7 += 1;
                    if (s7 as i32) >= self.ram.ri32(s1 + 0xc) {
                        break;
                    }
                }
            }
            if !s4 {
                let p = self.ram.r32(s1 + 0x18);
                let f = self.ram.r32(p);
                self.ram.w32(p, f | 0x100);
                self.ram.w32(s1, 0xf0);
            }
            let n = self.ram.r32(s1 + 0x14);
            self.ram.w32(s1 + 0x14, n.wrapping_add(1));
        }
        self.f_11176c(0, 5);
        self.f_111e68(0x11, 7, 0, 0);
        self.f_11c2d8();
        self.f_16e1f0(self.ram.r32(s1 + 0x1c), 0);
        self.f_170688(self.ram.r32(s1 + 0x1c));
        self.f_16eb68(self.ram.r32(s1 + 0x1c));
        0
    }

    /// 0x1448e4: a fade record cleared (flags, two halfwords, level, rate).
    pub(crate) fn f_1448e4(&mut self, a0: u32) {
        self.ram.w32(a0, 0);
        self.ram.w16(a0 + 4, 0);
        self.ram.w16(a0 + 6, 0);
        self.ram.w32(a0 + 8, 0);
        self.ram.w32(a0 + 0xc, 0);
    }

    /// 0x1448fc: a fade record stepped (flag 1 on): the level (+8) moves by the rate (+0xc) between 0 and 1; at an
    /// end it bounces (flag 2), wraps (flag 4) or stops (rate 0, flag 0x20); once stopped the rate ramps up by a
    /// constant and the record turns off past 1.
    pub(crate) fn f_1448fc(&mut self, a0: u32) {
        let v1 = self.ram.r32(a0);
        if v1 & 1 == 0 {
            return;
        }
        let f1 = self.ram.rf32(a0 + 0xc);
        if v1 & 0x20 != 0 {
            if 1.0 < f1 {
                self.ram.w32(a0, v1 & 0xffff_fffe);
            }
            let d = self.f_1ea918(self.ram.rf32(a0 + 0xc));
            let d = self.f_1e9490(d, self.ram.r64(0x001f_f178));
            let r = self.f_1e9d20(d);
            self.ram.wf32(a0 + 0xc, r);
            return;
        }
        if f1 < 0.0 {
            let f0 = self.ram.rf32(a0 + 8) + f1;
            self.ram.wf32(a0 + 8, f0);
            if !(f0 <= 0.0) {
                return;
            }
            self.ram.wf32(a0 + 8, 0.0);
            if self.ram.r32(a0) & 2 != 0 {
                self.ram.wf32(a0 + 0xc, -f1);
                return;
            }
            if self.ram.r32(a0) & 4 != 0 {
                self.ram.wf32(a0 + 8, 1.0);
                return;
            }
            self.ram.w32(a0 + 0xc, 0);
        } else {
            let f1 = self.ram.rf32(a0 + 0xc);
            if !(0.0 < f1) {
                return;
            }
            let f0 = self.ram.rf32(a0 + 8) + f1;
            self.ram.wf32(a0 + 8, f0);
            if !(1.0 <= f0) {
                return;
            }
            self.ram.wf32(a0 + 8, 1.0);
            if self.ram.r32(a0) & 2 != 0 {
                self.ram.wf32(a0 + 0xc, -f1);
                return;
            }
            if self.ram.r32(a0) & 4 != 0 {
                self.ram.w32(a0 + 8, 0);
                return;
            }
            self.ram.w32(a0 + 0xc, 0);
        }
        let f = self.ram.r32(a0);
        self.ram.w32(a0, f | 0x20);
    }

    /// 0x144a74: light a0 (number at +4) of the light set a3 at the time f12 (a1 / a2 the direction's ends): the
    /// colour blended between +0x20 and +0x30 by +8 and faded out between the times +0x2c and +0x3c, eased (flag
    /// 0x10) or set into 0x1f47a0's colours and kept in the set's copy at 0x1f4700; the direction into 0x1f4760..;
    /// past its end (or flag 0x20) an eased light eases to 0x1f46a0's colour instead.
    pub(crate) fn f_144a74(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
        let b = 0x001f_4650u32;
        let s5 = self.ram.ri16(a0 + 4) as i32 as u32;
        let s7 = a3;
        let mut f2 = 1.0f32;
        let f1 = self.ram.rf32(a0 + 0x2c);
        let f0 = self.ram.rf32(a0 + 0x3c);
        let ease_to_base = if self.ram.r32(a0) & 0x20 != 0 {
            true
        } else if f0 < f12 {
            if self.ram.r32(a0) & 0x10 == 0 {
                return;
            }
            true
        } else {
            false
        };
        let s2 = s5 << 4;
        if ease_to_base {
            let s6 = b + 0x150 + s2;
            let s0 = s7.wrapping_mul(0x30).wrapping_add(s2).wrapping_add(b);
            let tgt = b.wrapping_add(s2);
            for (k, c) in [(0u32, 0x001f_f180u32), (4, 0x001f_f188), (8, 0x001f_f190)] {
                let cur = self.ram.rf32(s0 + 0xb0 + k);
                let t = self.ram.rf32(tgt + 0x50 + k);
                let v = cur as f64 + (t - cur) as f64 * dconst(&self.ram, c);
                self.ram.wf32(s6 + k, v as f32);
            }
            for k in [0u32, 4, 8] {
                let v = self.ram.r32(s6 + k);
                self.ram.w32(s0 + 0xb0 + k, v);
            }
            return;
        }
        if f1 < f12 {
            f2 = (f0 - f12) / (f0 - f1);
        }
        let t = self.ram.rf32(a0 + 8);
        let col = vscale(vlerp(self.ram.rv4(a0 + 0x20), self.ram.rv4(a0 + 0x30), t), f2);
        let dir = vnorm(vsub(self.ram.rv4(a2), self.ram.rv4(a1)));
        if self.ram.r32(a0) & 0x10 != 0 {
            let s0 = s7.wrapping_mul(0x30).wrapping_add(s2).wrapping_add(b);
            for (k, c) in [(0u32, 0x001f_f198u32), (4, 0x001f_f1a0), (8, 0x001f_f1a8)] {
                let cur = self.ram.rf32(s0 + 0xb0 + k);
                let v = cur as f64 + (col[k as usize / 4] - cur) as f64 * dconst(&self.ram, c);
                self.ram.wf32(b + s2 + 0x150 + k, v as f32);
            }
        } else {
            self.ram.wf32(b + s2 + 0x150, col[0]);
            self.ram.wf32(b + s2 + 0x154, col[1]);
            self.ram.wf32(b + s2 + 0x158, col[2]);
        }
        let d = s2.wrapping_add(s7.wrapping_mul(0x30)).wrapping_add(b);
        for k in [0u32, 4, 8] {
            let v = self.ram.r32(b + s2 + 0x150 + k);
            self.ram.w32(d + 0xb0 + k, v);
        }
        let v1 = b + (s5 << 2);
        self.ram.wf32(v1 + 0x110, dir[0]);
        self.ram.wf32(v1 + 0x120, dir[1]);
        self.ram.wf32(v1 + 0x130, dir[2]);
    }

    /// 0x144e9c: the ambient light's direction (slot a3 + 3 of 0x1f4650): the reverse of the normalized a2 - a1,
    /// its y always pointing up (negative); nothing when the light is off (flag 0x20).
    pub(crate) fn f_144e9c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
        if self.ram.r32(a0) & 0x20 != 0 {
            return;
        }
        let _ = f12;
        let n = vnorm(vsub(self.ram.rv4(a2), self.ram.rv4(a1)));
        let v0 = (a3.wrapping_add(3) << 4).wrapping_add(0x001f_4650);
        self.ram.wf32(v0, -n[0]);
        if n[1] < 0.0 {
            self.ram.wf32(v0 + 4, n[1]);
        } else {
            self.ram.wf32(v0 + 4, -n[1]);
        }
        self.ram.wf32(v0 + 8, -n[2]);
    }

    // ---- functions outside 0x142000..0x148000 the tasks above call that the port had no stub for

    /// 0x121308: the velocity a0 bounced off the plane normal a1 (reflected when heading into it) and damped by
    /// 1 - f12.
    pub(crate) fn f_121308(&mut self, a0: u32, a1: u32, f12: f32) {
        let n = self.ram.rv4(a1);
        let v = self.ram.rv4(a0);
        let f1 = vdot(n, v);
        if 0.0 <= f1 {
            return;
        }
        let f2 = f1 * -2.0;
        let x = f2 * self.ram.rf32(a1) + self.ram.rf32(a0);
        self.ram.wf32(a0, x);
        let y = f2 * self.ram.rf32(a1 + 4) + self.ram.rf32(a0 + 4);
        self.ram.wf32(a0 + 4, y);
        let z = f2 * self.ram.rf32(a1 + 8) + self.ram.rf32(a0 + 8);
        self.ram.wf32(a0 + 8, z);
        let k = 1.0 - f12;
        let v = vscale(self.ram.rv4(a0), k);
        self.ram.wv4(a0, v);
    }

    /// 0x16e1f0: a model object's matrices (+0x1c) saved to its rest copy (+0x20), when it has one.
    pub(crate) fn f_16e1f0(&mut self, a0: u32, a1: u32) {
        let _ = a1;
        if a0 == 0 || self.ram.r32(a0 + 0x20) == 0 {
            return;
        }
        let v0 = self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c);
        let mut v1 = self.ram.r32(v0 + 0x1c);
        if v1 == 0 {
            v1 = self.ram.r32(v0 + 0xc);
        }
        let n = v1.wrapping_add(self.ram.r32(v0 + 0x24)) << 6;
        let dst = self.ram.r32(a0 + 0x20);
        let src = self.ram.r32(a0 + 0x1c);
        self.ram.copy(dst, src, n);
    }

    /// 0x145014: a stage object's lights (a0's eight light records at +0xd0, 0x40 apart) toward the point a1 for the
    /// light set a2: each lit record's position (+0xe0, carried by the camera's inverse view and offset by its eye
    /// when flag 0x40) sets the ambient direction (flag 8, 0x144e9c); for each of the three light slots the nearest
    /// record of that slot (+0xd4) is applied (0x144a74).
    pub(crate) fn f_145014(&mut self, a0: u32, a1: u32, a2: u32) {
        let s1 = a0;
        let s2 = a1;
        let s6 = a2;
        let sp = push(&mut self.ram, 0x20);
        for s4 in 0..3i32 {
            let mut f20 = gpf(&self.ram, 0x7ecc);
            let mut s3: i32 = -1;
            for s0 in 0..8u32 {
                let rec = s1 + (s0 << 6);
                let fl = self.ram.r32(rec + 0xd0);
                if fl & 1 == 0 {
                    continue;
                }
                self.ram.copy(sp, rec + 0xe0, 16);
                if fl & 0x40 != 0 {
                    self.ram.wf32(sp + 0xc, 1.0);
                    // the view matrix at 0x1f4550 transposed (its columns as rows)
                    let m0 = self.ram.rv4(0x001f_4550);
                    let m1 = self.ram.rv4(0x001f_4560);
                    let m2 = self.ram.rv4(0x001f_4570);
                    let m3 = self.ram.rv4(0x001f_4580);
                    let t0 = [m0[0], m1[0], m2[0], m3[0]];
                    let t1 = [m0[1], m1[1], m2[1], m3[1]];
                    let t2 = [m0[2], m1[2], m2[2], m3[2]];
                    let p = self.ram.rv4(sp);
                    let mut r = [0.0f32; 4];
                    for (k, o) in r.iter_mut().enumerate() {
                        *o = t0[k] * p[0] + t1[k] * p[1] + t2[k] * p[2];
                    }
                    let r = vadd(r, self.ram.rv4(0x001f_4520));
                    self.ram.wv4(sp, r);
                }
                if self.ram.r32(rec + 0xd0) & 8 != 0 {
                    self.f_144e9c(rec + 0xd0, sp, s2, s6, f20);
                }
                if self.ram.ri16(rec + 0xd4) as i32 == s4 {
                    let d = vlen(vsub(self.ram.rv4(s2), self.ram.rv4(sp)));
                    if d < f20 {
                        f20 = d;
                        s3 = s0 as i32;
                        self.ram.copy(sp + 0x10, sp, 16);
                    }
                }
            }
            if s3 >= 0 {
                self.f_144a74(s1 + ((s3 as u32) << 6) + 0xd0, sp + 0x10, s2, s6, f20);
            }
        }
        pop(&mut self.ram, 0x20);
    }

    /// 0x145298: a stage object's record cleared (its fields 0, +0x6c 2), its matrix at +0x90 the identity and its
    /// eight light records reset (0x1448e4).
    pub(crate) fn f_145298(&mut self, a0: u32) -> u32 {
        for o in [0x00u32, 0x04, 0x08, 0x10, 0x14, 0x18, 0x1c, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x34, 0x38, 0x3c, 0x40, 0x44, 0x48, 0x50, 0x54, 0x58, 0x5c, 0x60, 0x64, 0x68] {
            self.ram.w32(a0 + o, 0);
        }
        self.ram.w32(a0 + 0x6c, 2);
        for o in [0x70u32, 0x74, 0x78, 0x7c, 0x80] {
            self.ram.w32(a0 + o, 0);
        }
        self.ram.wv4(a0 + 0xc0, [0.0, 0.0, 0.0, 1.0]);
        self.ram.wv4(a0 + 0xb0, [0.0, 0.0, 1.0, 0.0]);
        self.ram.wv4(a0 + 0xa0, [0.0, 1.0, 0.0, 0.0]);
        self.ram.wv4(a0 + 0x90, [1.0, 0.0, 0.0, 0.0]);
        for i in 0..8u32 {
            self.f_1448e4(a0 + (i << 6) + 0xd0);
        }
        0
    }

    /// 0x145394: a stage object's models (+0x28..+0x3c) and collision sets (+0x60..+0x68) given back.
    pub(crate) fn f_145394(&mut self, a0: u32) {
        for o in [0x28u32, 0x2c, 0x30, 0x34, 0x38, 0x3c] {
            let p = self.ram.r32(a0 + o);
            if p != 0 {
                self.f_16e24c(p);
            }
            self.ram.w32(a0 + o, 0);
        }
        for o in [0x60u32, 0x64, 0x68] {
            let p = self.ram.r32(a0 + o);
            if p != 0 {
                self.f_125e14(p, 0x001f_50a8);
            }
            self.ram.w32(a0 + o, 0);
        }
    }

    /// 0x145498: a stage object (its breakables at +0x5c, +0x58 of them, 0x30 each) set to state a1: its floor
    /// height measured (0x145998 into +0x80), flags 3 / 0x43 / 0x83 for states 0 / 4 / 5, state 3 turning its
    /// collision faces back on; each breakable's counter (+0xa) reset (0), ended (-1, state 3) or at its last frame
    /// (state 2).
    pub(crate) fn f_145498(&mut self, a0: u32, a1: u32) {
        let s0 = a0;
        let s1 = a1;
        if self.ram.r32(s0 + 0x5c) == 0 {
            return;
        }
        let sp = push(&mut self.ram, 0x10);
        self.ram.w32(sp, 0);
        let y = gpf(&self.ram, 0x7ec8);
        self.ram.wf32(sp + 4, y);
        self.ram.w32(sp + 8, 0);
        self.ram.wf32(sp + 0xc, 1.0);
        self.f_145998(sp, s0 + 0x80);
        pop(&mut self.ram, 0x10);
        let f = self.ram.r32(s0);
        self.ram.w32(s0, f & 0xffff_fffc);
        match s1 {
            0 => {
                let f = self.ram.r32(s0);
                self.ram.w32(s0, f | 3);
            }
            3 => {
                let c = self.ram.r32(s0 + 0x60);
                self.f_125e60(c, 0);
                let mut i: u32 = 0;
                if self.ram.ri32(self.ram.r32(s0 + 0x60) + 0x34) > 0 {
                    loop {
                        let p = (i << 6).wrapping_add(self.ram.r32(self.ram.r32(s0 + 0x60) + 0x3c));
                        let v = self.ram.r32(p);
                        if v & 0x003f_0000 != 0x0010_0000 {
                            self.ram.w32(p, v | 1);
                        }
                        i += 1;
                        if (i as i32) >= self.ram.ri32(self.ram.r32(s0 + 0x60) + 0x34) {
                            break;
                        }
                    }
                }
            }
            4 => {
                let f = self.ram.r32(s0);
                self.ram.w32(s0, f | 0x43);
            }
            5 => {
                let f = self.ram.r32(s0);
                self.ram.w32(s0, f | 0x83);
            }
            _ => {}
        }
        if self.ram.ri32(s0 + 0x58) <= 0 {
            return;
        }
        let mut i: u32 = 0;
        loop {
            let p = i.wrapping_mul(0x30).wrapping_add(self.ram.r32(s0 + 0x5c));
            match s1 {
                0 | 1 | 4 | 5 => self.ram.w16(p + 0xa, 0),
                2 => {
                    let v = self.ram.r16(p + 8).wrapping_sub(1);
                    self.ram.w16(p + 0xa, v);
                }
                3 => self.ram.w16(p + 0xa, 0xffff),
                _ => {}
            }
            i += 1;
            if (i as i32) >= self.ram.ri32(s0 + 0x58) {
                break;
            }
        }
    }

    /// 0x145694: a breakable (a1) of stage object a0 shown on model a2 (a3: its broken model, flag 0x10): by its
    /// counter (+0xa: running, past half, ended) the whole / cracked / broken parts (+0xc, +0xe, +0x10, +0x1c,
    /// +0x1e) are hidden or shown, the parts' offsets cleared and the shown one placed at its offset (+0x20).
    pub(crate) fn f_145694(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let s4 = a0;
        let s0 = a1;
        let s1 = a2;
        let zero = [0.0f32, 0.0, 0.0, 1.0];
        let mut s3 = 0;
        let mut s2 = self.ram.ri16(s0 + 0xc) as i32;
        if a3 == 0 {
            if self.ram.r32(s0) & 0x10 != 0 {
                return;
            }
        } else if self.ram.r32(s0) & 0x10 == 0 {
            return;
        }
        let v0 = self.ram.ri16(s0 + 0xa) as i32;
        if v0 < 0 {
            s3 = 2;
            s2 = self.ram.ri16(s0 + 0x10) as i32;
        } else {
            let n = self.ram.ri16(s0 + 8) as i32;
            let half = (n + ((n as u32 >> 31) as i32)) >> 1;
            if half < self.ram.ri16(s0 + 0xa) as i32 {
                s3 = 1;
                s2 = self.ram.ri16(s0 + 0xe) as i32;
            }
        }
        let flags_of = |m: &mut Self, part: u32| -> u32 {
            let p = m.f_16e44c(s1, part);
            (p << 7).wrapping_add(m.ram.r32(m.ram.r32(m.ram.r32(s1 + 0x10) + 0x1c) + 8))
        };
        for o in [0xcu32, 0xe] {
            let a1v = self.ram.ri16(s0 + o) as i32;
            if a1v >= 0 {
                let idx = self.f_16e40c(s1, a1v as u32);
                let p = idx.wrapping_mul(0xb0).wrapping_add(self.ram.r32(s1 + 0x14)).wrapping_add(0x50);
                self.ram.wv4(p, zero);
                let part = self.ram.ri16(s0 + o) as i32 as u32;
                let h = flags_of(self, part);
                let v = self.ram.r16(h);
                self.ram.w16(h, v | 2);
            }
        }
        let a1v = self.ram.ri16(s0 + 0x10) as i32;
        if a1v >= 0 {
            let h = flags_of(self, a1v as u32);
            let v = self.ram.r16(h);
            self.ram.w16(h, v | 2);
        }
        let a1v = self.ram.ri16(s0 + 0x1c) as i32;
        if a1v >= 0 {
            let h = flags_of(self, a1v as u32);
            let v = self.ram.r16(h);
            self.ram.w16(h, v & 0xfffd);
            let show = (self.ram.r32(s4) & 0x10 != 0 && self.ram.r32(s0) & 0x10 == 0) || s3 == 2;
            if show {
                let v = self.ram.r16(h);
                self.ram.w16(h, v | 2);
            }
        }
        let a1v = self.ram.ri16(s0 + 0x1e) as i32;
        if a1v >= 0 {
            let h = flags_of(self, a1v as u32);
            let v = self.ram.r16(h) & 0xfffd;
            self.ram.w16(h, v);
            if s3 < 2 {
                self.ram.w16(h, v | 2);
            }
        }
        if s2 >= 0 {
            let h = flags_of(self, s2 as u32);
            let v = self.ram.r16(h);
            self.ram.w16(h, v & 0xfffd);
            if s3 == 2 {
                self.ram.wv4(s0 + 0x20, zero);
            }
            self.ram.wf32(s0 + 0x2c, 1.0);
            let idx = self.f_16e40c(s1, s2 as u32);
            let p = idx.wrapping_mul(0xb0).wrapping_add(self.ram.r32(s1 + 0x14)).wrapping_add(0x50);
            self.ram.copy(p, s0 + 0x20, 16);
        }
    }

    /// 0x145984: the stage's floor height (the stage record at 0x1f54f4's object +0x2c, its +0x80).
    pub(crate) fn f_145984(&mut self) -> f32 {
        let v = self.ram.r32(self.ram.r32(0x001f_54f4) + 0x2c);
        self.ram.rf32(v + 0x80)
    }

    /// 0x145998: the floor under the point a0 (a vertical probe from +y0 to +y1 above it against the collision
    /// faces, then the walls): its height into a1; 1 when found on the second pass (the first pass's hit gives 0).
    pub(crate) fn f_145998(&mut self, a0: u32, a1: u32) -> u32 {
        let s0 = a0;
        let s2 = a1;
        let sp = push(&mut self.ram, 0x40);
        let s3 = 0x001f_41c0u32;
        self.ram.w32(sp, 8);
        self.ram.w32(sp + 4, s3);
        self.ram.w32(sp + 0xc, s3);
        self.ram.copy(sp + 0x20, s0, 16);
        self.ram.copy(sp + 0x30, s0, 16);
        let y0 = gpf(&self.ram, 0x7ec4);
        self.ram.wf32(sp + 0x24, y0);
        let y1 = gpf(&self.ram, 0x7ec0);
        self.ram.wf32(sp + 0x34, y1);
        self.ram.w32(sp + 0x2c, 0);
        self.ram.w32(sp + 0x3c, 0);
        self.ram.w32(s2, 0);
        let mut r = 0;
        if self.f_12711c(sp, 2, 0, 0x001f_50a8) != 0 {
            if self.f_126d18(s0, 0x001f_50a8) != 0 {
                let v = self.ram.r32(s3 + 0x7c);
                let y = self.ram.r32(v + 0x14);
                self.ram.w32(s2, y);
            }
        } else if self.f_12711c(sp, 4, 0, 0x001f_50a8) != 0 && self.f_126d18(s0, 0x001f_50a8) != 0 {
            let v = self.ram.r32(0x001f_423c);
            let y = self.ram.r32(v + 0x14);
            self.ram.w32(s2, y);
            r = 1;
        }
        pop(&mut self.ram, 0x40);
        r
    }

    /// 0x145ab0: a stage object's breakables hit with strength a1 by attack type a2 (0..1 light, 2 heavy, 3
    /// throw): their counters advance (sounds at the crack stages, the faces at +0x14 turned on when one ends), a
    /// shake starts (flag 1, half the strength up to 50), and an ended breakable shatters (sound, its collision
    /// face +0x64 turned off, the shatter effect 0x143260 when it has one).
    pub(crate) fn f_145ab0(&mut self, a0: u32, a1: u32, a2: u32) {
        #[derive(Clone, Copy)]
        enum L {
            Entry,
            Cec,
            Cf0(u32),
            Dbc,
            Db8,
            Dc0(i32),
            Dc8,
            C98,
            C48,
            D3c,
            Bf4,
            Bf8(u32),
            Next,
        }
        let s2 = a0;
        let mut s1 = a1 as i32;
        let s4 = a2 as i32;
        if self.ram.r32(s2 + 0x64) == 0 || self.ram.ri32(s2 + 0x58) <= 0 {
            return;
        }
        let mut s3: u32 = 0;
        loop {
            let s0 = s3.wrapping_mul(0x30).wrapping_add(self.ram.r32(s2 + 0x5c));
            let s5 = (s3 << 6).wrapping_add(self.ram.r32(self.ram.r32(s2 + 0x64) + 0x3c));
            let sound = |m: &mut Self, k: i32| {
                let n = (m.ram.ri16(s0 + 0x18) as i32).wrapping_add(k);
                m.f_1c5128(0x300, n as u32);
            };
            let mut l = L::Entry;
            loop {
                l = match l {
                    L::Entry => {
                        if (self.ram.ri16(s0 + 0xa) as i32) < 0 || self.ram.rf32(s5 + 0x1c) == 0.0 {
                            L::Next
                        } else if s4 == 2 {
                            L::C48
                        } else if s4 < 3 {
                            if s4 < 0 {
                                L::Dc0(self.ram.ri16(s0 + 0xa) as i32)
                            } else {
                                let v1 = self.ram.r32(s0);
                                if v1 & 1 != 0 {
                                    L::Dc0(self.ram.ri16(s0 + 0xa) as i32)
                                } else if v1 & 8 != 0 {
                                    L::Cf0(self.ram.r32(s0))
                                } else {
                                    let c = self.ram.ri16(s0 + 0xa) as i32;
                                    if c < 0 {
                                        L::Cec
                                    } else if s1 < 0x14 {
                                        L::Bf8(self.ram.r16(s0 + 0xa) as u32)
                                    } else {
                                        let a1v = c.wrapping_add(s1);
                                        let n = self.ram.ri16(s0 + 8) as i32;
                                        if a1v >= n {
                                            L::Bf4
                                        } else {
                                            let half = (n + ((n as u32 >> 31) as i32)) >> 1;
                                            if half < a1v {
                                                sound(self, 1);
                                                L::Bf4
                                            } else {
                                                sound(self, 0);
                                                L::Bf8(self.ram.r16(s0 + 0xa) as u32)
                                            }
                                        }
                                    }
                                }
                            }
                        } else if s4 == 3 {
                            L::D3c
                        } else {
                            L::Dc0(self.ram.ri16(s0 + 0xa) as i32)
                        }
                    }
                    L::Bf4 => L::Bf8(self.ram.r16(s0 + 0xa) as u32),
                    L::Bf8(v0) => {
                        let v = v0.wrapping_add(s1 as u32);
                        self.ram.w16(s0 + 0xa, v as u16);
                        if (v as u16 as i16 as i32) < self.ram.ri16(s0 + 8) as i32 {
                            L::Cf0(self.ram.r32(s0))
                        } else if self.ram.r32(s0) & 4 != 0 {
                            self.ram.w16(s0 + 0xa, 0xffff);
                            L::C98
                        } else if self.ram.r32(s2) & 2 == 0 {
                            self.ram.w16(s0 + 0xa, 0xffff);
                            L::Cec
                        } else {
                            let v = self.ram.r16(s0 + 8).wrapping_sub(1);
                            self.ram.w16(s0 + 0xa, v);
                            L::Cec
                        }
                    }
                    L::C48 => {
                        if self.ram.r32(s0) & 8 != 0 {
                            L::Cf0(self.ram.r32(s0))
                        } else if (self.ram.ri16(s0 + 0xa) as i32) < 0 {
                            L::Cec
                        } else {
                            sound(self, 1);
                            let v = self.ram.r16(s0 + 0xa).wrapping_add(s1 as u16);
                            self.ram.w16(s0 + 0xa, v);
                            if self.ram.r32(s0) & 4 != 0 {
                                self.ram.w16(s0 + 0xa, 0xffff);
                                L::C98
                            } else {
                                let v1 = self.ram.ri16(s0 + 0xa) as i32;
                                if v1 < self.ram.ri16(s0 + 8) as i32 {
                                    L::Cec
                                } else {
                                    let n = self.ram.r16(s0 + 8);
                                    if self.ram.r32(s2) & 1 != 0 {
                                        self.ram.w16(s0 + 0xa, n.wrapping_sub(1));
                                    } else {
                                        self.ram.w16(s0 + 0xa, 0xffff);
                                    }
                                    L::Cec
                                }
                            }
                        }
                    }
                    L::C98 => {
                        let v1 = self.ram.ri16(s0 + 0x14) as i32;
                        if v1 >= 0 {
                            let p = ((v1 as u32) << 6).wrapping_add(self.ram.r32(self.ram.r32(s2 + 0x60) + 0x3c));
                            let v = self.ram.r32(p);
                            self.ram.w32(p, v | 1);
                        }
                        L::Cec
                    }
                    L::Cec => L::Cf0(self.ram.r32(s0)),
                    L::Cf0(a0v) => {
                        if a0v & 2 != 0 {
                            L::Dc0(self.ram.ri16(s0 + 0xa) as i32)
                        } else {
                            if s1 >= 0x65 {
                                s1 = 100;
                            }
                            self.ram.w32(s0 + 0x20, 0);
                            self.ram.w32(s0 + 0x24, 0);
                            self.ram.wf32(s0 + 0x28, (s1 / 2) as f32);
                            self.ram.w32(s0 + 0x2c, 0);
                            self.ram.w32(s0, a0v | 1);
                            L::Dbc
                        }
                    }
                    L::D3c => {
                        if self.ram.r32(s0) & 8 != 0 {
                            L::Dc0(self.ram.ri16(s0 + 0xa) as i32)
                        } else if (self.ram.ri16(s0 + 0xa) as i32) < 0 {
                            L::Dc8
                        } else {
                            sound(self, 1);
                            let v = self.ram.r16(s0 + 0xa).wrapping_add(s1 as u16);
                            self.ram.w16(s0 + 0xa, v);
                            if self.ram.r32(s0) & 4 != 0 {
                                let v1 = self.ram.ri16(s0 + 0x14) as i32;
                                if v1 >= 0 {
                                    let p = ((v1 as u32) << 6).wrapping_add(self.ram.r32(self.ram.r32(s2 + 0x60) + 0x3c));
                                    let v = self.ram.r32(p);
                                    self.ram.w32(p, v | 1);
                                }
                                L::Db8
                            } else {
                                let v0 = self.ram.ri16(s0 + 0xa) as i32;
                                if v0 < self.ram.ri16(s0 + 8) as i32 {
                                    L::Dc0(self.ram.ri16(s0 + 0xa) as i32)
                                } else {
                                    L::Db8
                                }
                            }
                        }
                    }
                    L::Db8 => {
                        self.ram.w16(s0 + 0xa, 0xffff);
                        L::Dbc
                    }
                    L::Dbc => L::Dc0(self.ram.ri16(s0 + 0xa) as i32),
                    L::Dc0(v0) => {
                        if v0 >= 0 {
                            L::Next
                        } else {
                            L::Dc8
                        }
                    }
                    L::Dc8 => {
                        sound(self, 2);
                        let v = self.ram.r32(s5);
                        self.ram.w32(s5, v | 1);
                        self.ram.w32(s0 + 0x20, 0);
                        self.ram.w32(s0 + 0x24, 0);
                        self.ram.w32(s0 + 0x28, 0);
                        self.ram.w32(s0 + 0x2c, 0);
                        if self.ram.ri16(s0 + 0x16) >= 0 {
                            self.f_143260(s2, s0, s4 as u32);
                        }
                        L::Next
                    }
                    L::Next => break,
                };
            }
            s3 += 1;
            if (s3 as i32) >= self.ram.ri32(s2 + 0x58) {
                break;
            }
        }
    }

    /// 0x145e50: a stage object's step: its lights' fades stepped; every +0x6c frames its breakables' shakes damp
    /// (stopping when small); each breakable's parts shown on both models and its collision face off once ended;
    /// with the damage at +0x74 past 2000 (and not yet burst) the burst effect starts at the fighters' midpoint, the
    /// object bursting (flag 0x10, sound) when both fighters are knocked down; its floor height measured.
    pub(crate) fn f_145e50(&mut self, a0: u32) {
        let s2 = a0;
        for i in 0..8u32 {
            self.f_1448fc(s2 + (i << 6) + 0xd0);
        }
        let c = self.ram.r32(s2 + 0x70);
        if c == 0 {
            let r = self.ram.r32(s2 + 0x6c);
            self.ram.w32(s2 + 0x70, r);
            if self.ram.ri32(s2 + 0x58) > 0 {
                let f3 = gpf(&self.ram, 0x7ebc);
                let f1 = gpf(&self.ram, 0x7eb8);
                let small = |x: f32| if x < 0.0 { -x < f1 } else { x < f1 };
                let mut s3: u32 = 0;
                loop {
                    let s0 = s3.wrapping_mul(0x30).wrapping_add(self.ram.r32(s2 + 0x5c));
                    if self.ram.r32(s0) & 1 != 0 {
                        let v = vscale(self.ram.rv4(s0 + 0x20), f3);
                        self.ram.wv4(s0 + 0x20, v);
                        if small(self.ram.rf32(s0 + 0x20)) && small(self.ram.rf32(s0 + 0x24)) && small(self.ram.rf32(s0 + 0x28)) {
                            let f = self.ram.r32(s0);
                            self.ram.w32(s0, f & 0xffff_fffe);
                            self.ram.w32(s0 + 0x20, 0);
                            self.ram.w32(s0 + 0x24, 0);
                            self.ram.w32(s0 + 0x28, 0);
                            self.ram.w32(s0 + 0x2c, 0);
                        }
                    }
                    s3 += 1;
                    if (s3 as i32) >= self.ram.ri32(s2 + 0x58) {
                        break;
                    }
                }
            }
        } else {
            self.ram.w32(s2 + 0x70, c.wrapping_sub(1));
        }
        if self.ram.ri32(s2 + 0x58) > 0 {
            let mut s3: u32 = 0;
            loop {
                let s0 = s3.wrapping_mul(0x30).wrapping_add(self.ram.r32(s2 + 0x5c));
                let s1 = (s3 << 6).wrapping_add(self.ram.r32(self.ram.r32(s2 + 0x64) + 0x3c));
                let v = self.ram.r32(s1);
                self.ram.w32(s1, v & 0xffff_fffe);
                let m = self.ram.r32(s2 + 0x30);
                self.f_145694(s2, s0, m, 0);
                let m = self.ram.r32(s2 + 0x38);
                if m != 0 {
                    self.f_145694(s2, s0, m, 1);
                }
                s3 += 1;
                if (self.ram.ri16(s0 + 0xa) as i32) < 0 {
                    let v = self.ram.r32(s1);
                    self.ram.w32(s1, v | 1);
                }
                if (s3 as i32) >= self.ram.ri32(s2 + 0x58) {
                    break;
                }
            }
        }
        let sp = push(&mut self.ram, 0x20);
        if self.ram.r32(s2) & 0x10 == 0 && self.ram.ri32(s2 + 0x74) >= 0x7d0 {
            let mut a = false;
            let mut b = false;
            let p1 = self.ram.r32(0x001f_54f8);
            let p2 = self.ram.r32(0x001f_54fc);
            if p1 == 0 || p2 == 0 {
                pop(&mut self.ram, 0x20);
                return;
            }
            let mask = 0x1000_0080_0000_8000u64;
            if self.ram.r32(p1 + 0x128) & 0x4010_0000 == 0 {
                a = self.ram.r64(p1 + 0x128) & mask != 0;
            }
            if self.ram.r32(p2 + 0x128) & 0x4010_0000 == 0 {
                if self.ram.r64(p2 + 0x128) & mask != 0 {
                    b = true;
                }
            }
            if self.ram.r32(p1 + 0x130) & 0x0081_0000 != 0 {
                a = false;
            }
            if self.ram.r32(p2 + 0x130) & 0x0081_0000 != 0 {
                b = false;
            }
            if self.ram.r32(p1 + 0x12c) & 0x8000_0000 != 0 {
                a = false;
            }
            if self.ram.r32(p2 + 0x12c) & 0x8000_0000 != 0 {
                b = false;
            }
            let mid = vlerp(self.ram.rv4(p1 + 0x180), self.ram.rv4(p2 + 0x180), 0.5);
            self.ram.wv4(sp + 0x10, mid);
            let m = self.ram.r32(s2 + 0x2c);
            self.f_143fa8(s2, m, sp + 0x10);
            if a && b {
                let f = self.ram.r32(s2);
                self.ram.w32(s2, f | 0x10);
                let faces = self.ram.r32(self.ram.r32(s2 + 0x60) + 0x3c);
                let v = self.ram.r32(faces + 0x140);
                self.ram.w32(faces + 0x140, v & 0xffff_fffe);
                let faces = self.ram.r32(self.ram.r32(s2 + 0x60) + 0x3c);
                let v = self.ram.r32(faces);
                self.ram.w32(faces, v | 1);
                self.f_1c5128(0x300, 0x407);
            }
        }
        self.ram.w32(sp, 0);
        let y = gpf(&self.ram, 0x7eb4);
        self.ram.wf32(sp + 4, y);
        self.ram.w32(sp + 8, 0);
        self.ram.wf32(sp + 0xc, 1.0);
        self.f_145998(sp, s2 + 0x80);
        pop(&mut self.ram, 0x20);
    }

    /// 0x146278: damage a1 added to a stage object (+0x74) until it reaches 2000, which marks it (flag 0x20) with a
    /// sound.
    pub(crate) fn f_146278(&mut self, a0: u32, a1: u32) {
        let v1 = self.ram.r32(a0);
        if v1 & 0x20 != 0 {
            return;
        }
        let d = self.ram.ri32(a0 + 0x74);
        if d >= 0x7d0 {
            return;
        }
        let n = (a1 as i32).wrapping_add(d);
        self.ram.wi32(a0 + 0x74, n);
        if n < 0x7d0 {
            return;
        }
        self.ram.w32(a0, v1 | 0x20);
        self.f_1c5128(0x300, 0x406);
    }

    /// 0x1462d8: whether the stage's object (0x1f54f4 +0x2c) is marked (flag 0x20) but not yet burst (0x10).
    pub(crate) fn f_1462d8(&mut self) -> u32 {
        let v = self.ram.r32(self.ram.r32(self.ram.r32(0x001f_54f4) + 0x2c));
        if v & 0x20 == 0 {
            return 0;
        }
        (v & 0x10 == 0) as u32
    }

    /// 0x146304: model object a0's parts shown or hidden by the view direction (0x1f4520 - 0x1f4530), mode a1: 0 /
    /// 3 hide the facing parts (flag 0x20) whose normal (+0x20 of the matrix) points away past a limit, 2 shows those
    /// facing it (past 0.75), 1 shows the parts of the view angle's sector groups (ten parts per group).
    pub(crate) fn f_146304(&mut self, a0: u32, a1: u32) {
        let s0 = a0;
        let mode = a1 as i32;
        let d = vnorm(vsub(self.ram.rv4(0x001f_4520), self.ram.rv4(0x001f_4530)));
        match mode {
            0 | 2 | 3 => {
                let f1 = match mode {
                    0 => gpf(&self.ram, 0x7eb0),
                    2 => 0.75,
                    _ => gpf(&self.ram, 0x7eac),
                };
                let mut a2: u32 = 0;
                while a2 < self.ram.r32(self.ram.r32(self.ram.r32(s0 + 0x10) + 0x1c) + 0x1c) {
                    let a0r = self.ram.r32(self.ram.r32(s0 + 0x10) + 0x1c);
                    let e = self.ram.ri16(a2.wrapping_mul(0x90).wrapping_add(self.ram.r32(a0r + 0x18)) + 0xe) as i32;
                    if e >= 0 {
                        let h = ((e as u32) << 7).wrapping_add(self.ram.r32(a0r + 8));
                        let v = self.ram.r16(h);
                        if v & 2 == 0 && v & 0x20 != 0 {
                            let n = self.ram.rv4((a2 << 6).wrapping_add(self.ram.r32(s0 + 0x1c)).wrapping_add(0x20));
                            let dot = vdot(d, n);
                            if mode == 2 {
                                if f1 < dot {
                                    self.ram.w16(h, v | 4);
                                }
                            } else if dot < f1 {
                                self.ram.w16(h, v & 0xffdb);
                            }
                        }
                    }
                    a2 += 1;
                }
            }
            1 => {
                let sp = push(&mut self.ram, 0x10);
                self.ram.wv4(sp, d);
                let ang = self.f_121064(sp) as i32;
                pop(&mut self.ram, 0x10);
                let t0: i32 = if ang >= 0 {
                    if ang < 0x2001 {
                        0x1c
                    } else if ang < 0x4001 {
                        0x20c
                    } else if ang >= 0x6001 {
                        0x380
                    } else {
                        0x304
                    }
                } else if ang >= -0x1fff {
                    0x38
                } else if ang >= -0x3fff {
                    0x70
                } else if ang < -0x5fff {
                    0x1c0
                } else {
                    0xe0
                };
                for a3 in 0..8u32 {
                    let v1 = a3 + 2;
                    if (t0 >> (v1 & 31)) & 1 == 0 {
                        continue;
                    }
                    for part in v1 * 10..v1 * 10 + 10 {
                        let a0r = self.ram.r32(self.ram.r32(s0 + 0x10) + 0x1c);
                        if part < self.ram.r32(a0r + 0x2c) {
                            let e = self.ram.ri16(self.ram.r32(a0r + 0x28).wrapping_add(part << 1)) as i32;
                            if e >= 0 {
                                let h = ((e as u32) << 7).wrapping_add(self.ram.r32(a0r + 8));
                                let v = self.ram.r16(h);
                                if v & 2 == 0 {
                                    self.ram.w16(h, v | 4);
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// 0x146808: whether model object a0's part a1 lies within the angle a2 of the view direction (both directions'
    /// angles by 0x121064).
    pub(crate) fn f_146808(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let idx = self.f_16e40c(a0, a1);
        let sp = push(&mut self.ram, 0x10);
        let p = self.ram.rv4((idx << 6).wrapping_add(self.ram.r32(a0 + 0x1c)).wrapping_add(0x30));
        self.ram.wv4(sp, vnorm(p));
        let s0 = self.f_121064(sp) as i32;
        let d = vnorm(vsub(self.ram.rv4(0x001f_4520), self.ram.rv4(0x001f_4530)));
        self.ram.wv4(sp, d);
        let v0 = self.f_121064(sp) as i32;
        pop(&mut self.ram, 0x10);
        let mut diff = s0.wrapping_sub(v0);
        if diff <= -1 {
            diff = v0.wrapping_sub(s0);
        }
        ((a2 as i32) >= diff) as u32
    }

    /// 0x1468fc: a wall record's debug print.
    pub(crate) fn f_1468fc(&mut self, a0: u32) {
        let _ = a0;
        self.f_1ebbd8(0x001f_f018);
    }

    /// 0x146930: a breakable's debug print, with its offset vector's (0x11ffd8).
    pub(crate) fn f_146930(&mut self, a0: u32) {
        self.f_1ebbd8(0x001f_f040);
        self.f_11ffd8(0x0020_ccd8, a0 + 0x20);
    }

    /// 0x146998: a stage object's debug print: its fields, then its walls' and breakables' records.
    pub(crate) fn f_146998(&mut self, a0: u32, a1: u32) {
        let _ = a1;
        let s1 = a0;
        let _ = self.f_1ea918(self.ram.rf32(s1 + 0x80));
        self.f_1ebbd8(0x001f_f080);
        self.f_1ebbd8(0x001f_f0a0);
        self.f_1ebbd8(0x001f_f0b8);
        self.f_1ebbd8(0x001f_f0d0);
        self.f_1ebbd8(0x001f_f100);
        self.f_1ebbd8(0x001f_f120);
        let mut i: u32 = 0;
        while (i as i32) < self.ram.ri32(s1 + 0x50) {
            let p = (i << 4).wrapping_add(self.ram.r32(s1 + 0x54));
            self.f_1468fc(p);
            i += 1;
        }
        let mut i: u32 = 0;
        while (i as i32) < self.ram.ri32(s1 + 0x58) {
            let p = i.wrapping_mul(0x30).wrapping_add(self.ram.r32(s1 + 0x5c));
            self.f_146930(p);
            i += 1;
        }
    }

    /// 0x147678: the camera's event cleared (0x1f421c 0, 0x1f4220 0x1000) and the event 0x800 sent.
    pub(crate) fn f_147678(&mut self) {
        self.ram.w32(0x001f_421c, 0);
        self.ram.w32(0x001f_4220, 0x1000);
        self.f_124d2c(0x800);
    }
}
