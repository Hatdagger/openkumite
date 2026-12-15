//! The PS2 game's code at 0x138000..0x13b000, ported (engine addition): see `prog` for the conventions.
//!
//! The fighters' movement (the ground velocity's falloff, the landing), the command input reader (the move list's
//! button sequences), the throw checks between the two fighters, the hit reactions' knock-back and the hit's
//! damage, stun and flags.
//!
//! State: none (the game's memory)

use super::super::Machine;

/// The game's sine table's pointer (gp - 0x7a1c): 0x4000 entries for a full turn, the cosine a quarter turn on.
const SIN_TABLE: u32 = 0x0020_c4d4;
/// Where this file's functions keep the stack locals they pass by address to other functions: the top of RAM is the
/// game's stack (the program's thread gets the memory up to 32 MiB); a function at A uses the 16-byte aligned
/// address `FRAMES + (A - 0x100000)`, so every function's locals have their own place (none of these functions
/// call themselves).
const FRAMES: u32 = 0x01f0_0000;

/// A function's stack locals' address (see `FRAMES`).
fn frame(addr: u32) -> u32 {
    (FRAMES + (addr - 0x0010_0000) + 15) & !15
}

/// A float's rounding of a double constant of the program's data.
fn dconst(m: &Machine, a: u32) -> f64 {
    f64::from_bits(m.ram.r64(a))
}

#[allow(clippy::too_many_arguments, clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return, clippy::manual_clamp, clippy::manual_range_contains)]
impl Machine {
    /// The sine table's entries for the angle `a` (0x10000 a turn): (sin, cos) as the program indexes them.
    fn b138_sincos(&self, a: i32) -> (f32, f32) {
        let t = self.ram.r32(SIN_TABLE);
        let v = a.wrapping_add(2);
        let s = self.ram.rf32(t.wrapping_add(v as u32 & 0xfffc));
        let c = self.ram.rf32(t.wrapping_add(((((v >> 2) as u32).wrapping_add(0x1000)) & 0x3fff) * 4));
        (s, c)
    }

    /// The four-float vector at `a` minus the one at `b` written to `dst` (VSUB.xyzw).
    fn b138_sub4(&mut self, dst: u32, a: u32, b: u32) {
        let (x, y) = (self.ram.rv4(a), self.ram.rv4(b));
        self.ram.wv4(dst, [x[0] - y[0], x[1] - y[1], x[2] - y[2], x[3] - y[3]]);
    }

    /// The matrix at `m` (four rows) times the vector `v` (VMULAx / VMADDAy / VMADDAz / VMADDw).
    fn b138_mat_vec(&self, m: u32, v: [f32; 4]) -> [f32; 4] {
        let (r0, r1, r2, r3) = (self.ram.rv4(m), self.ram.rv4(m + 0x10), self.ram.rv4(m + 0x20), self.ram.rv4(m + 0x30));
        let mut o = [0.0f32; 4];
        for k in 0..4 {
            o[k] = r0[k] * v[0] + r1[k] * v[1] + r2[k] * v[2] + r3[k] * v[3];
        }
        o
    }

    /// The xyz distance between the vectors at `a` and `b` (VSUB, VMUL, VADDy, VADDz, VSQRT).
    fn b138_dist(&self, a: [f32; 4], b: u32) -> f32 {
        let b = self.ram.rv4(b);
        let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }

    /// 0x1380fc: the fighter's height against its ground (0x15c): the airborne flags (0x12c 0x80 in the air, 0x100
    /// rising) set from the height (0x184) and the vertical speed (0x1c0, accel 0x1c4); landing (the next height at
    /// or under the ground, unless 0x128 0x1000000) stops the vertical motion, flags the landing (0x13c 0x80000) and
    /// puts the model on the ground.
    pub(crate) fn f_1380fc(&mut self, a0: u32) {
        let p = a0;
        let f5 = self.ram.rf32(p + 0x184);
        let f2 = self.ram.rf32(p + 0x1c0);
        let f4 = self.ram.rf32(p + 0x1c4);
        let f3 = self.ram.rf32(p + 0x15c);
        let v = self.ram.r32(p + 0x12c) & 0xffff_fe7f;
        self.ram.w32(p + 0x12c, v);
        let f1 = f5 - f3;
        if f1 < 0.5 && -0.5 < f1 && f4 == 0.0 && f2 == 0.0 {
            return;
        }
        let a = self.ram.r32(p + 0x12c) | 0x80;
        let f0 = f5 + f2 + self.ram.rf32(0x0020_bfa8);
        self.ram.w32(p + 0x12c, a);
        if f3 <= f0 && self.ram.r32(p + 0x128) & 0x0100_0000 == 0 {
            self.ram.w32(p + 0x12c, a & 0xffff_ff7f);
            let v = self.ram.r32(p + 0x13c) | 0x0008_0000;
            self.ram.w32(p + 0x13c, v);
            self.ram.wf32(p + 0x1c4, 0.0);
            self.ram.wf32(p + 0x1c0, 0.0);
            let obj = self.ram.r32(p + 0x110);
            let sp = frame(0x1380fc);
            let src = self.ram.r32(obj + 0x1c) + 0x30;
            self.ram.copy(sp, src, 16);
            self.ram.wf32(sp + 4, f3);
            self.f_170454(obj, sp);
            let obj = self.ram.r32(p + 0x110);
            self.f_16f7f4(obj);
        } else if 0.0 < f2 {
            let v = self.ram.r32(p + 0x12c) | 0x100;
            self.ram.w32(p + 0x12c, v);
        }
    }

    /// 0x138254: the fighter's ground motions added to its move (0x1f0 x, 0x1f8 z, 0x1b0 bit 0 moved): the walk (its
    /// direction 0x190 + 0x1b4, speed 0x1b8 with the acceleration 0x1bc, kept within +-1000, stopped when it changes
    /// sign) and the push (direction 0x1d4, speed 0x1d8 decaying by 0x1dc, kept within +-1000).
    pub(crate) fn f_138254(&mut self, a0: u32) {
        let p = a0;
        let dir = self.ram.ri32(p + 0x190).wrapping_add(self.ram.ri32(p + 0x1b4));
        let f2 = self.ram.rf32(p + 0x1b8);
        let clamp = |v: f32| {
            if v < -1000.0 {
                -1000.0
            } else if 1000.0 < v {
                1000.0
            } else {
                v
            }
        };
        if 0.0 < f2 || f2 < 0.0 {
            let positive = 0.0 < f2;
            let (s, c) = self.b138_sincos(dir);
            let x = -s * f2 + self.ram.rf32(p + 0x1f0);
            self.ram.wf32(p + 0x1f0, x);
            let z = -c * f2 + self.ram.rf32(p + 0x1f8);
            self.ram.wf32(p + 0x1f8, z);
            let v = self.ram.r32(p + 0x1b0) | 1;
            self.ram.w32(p + 0x1b0, v);
            let f0 = f2 + self.ram.rf32(p + 0x1bc);
            self.ram.wf32(p + 0x1b8, f0);
            let f0 = clamp(self.ram.rf32(p + 0x1b8));
            self.ram.wf32(p + 0x1b8, f0);
            let flipped = if positive { f0 < 0.0 } else { 0.0 < f0 };
            if flipped {
                self.ram.wf32(p + 0x1bc, 0.0);
                self.ram.wf32(p + 0x1b8, 0.0);
            }
        }
        let f2 = self.ram.rf32(p + 0x1d8);
        if 0.0 < f2 {
            let (s, c) = self.b138_sincos(self.ram.ri32(p + 0x1d4));
            let x = -s * f2 + self.ram.rf32(p + 0x1f0);
            self.ram.wf32(p + 0x1f0, x);
            let z = -c * f2 + self.ram.rf32(p + 0x1f8);
            self.ram.wf32(p + 0x1f8, z);
            let v = self.ram.r32(p + 0x1b0) | 1;
            self.ram.w32(p + 0x1b0, v);
            let f0 = f2 * self.ram.rf32(p + 0x1dc);
            self.ram.wf32(p + 0x1d8, f0);
            let f0 = clamp(self.ram.rf32(p + 0x1d8));
            self.ram.wf32(p + 0x1d8, f0);
        }
    }

    /// 0x1384e0: the fighter's model turned toward the opponent (0x24) when asked: 0x13c 0x20000 / 0x40000 toward the
    /// opponent model's position (the request 0x20000 taken), 0x13c 0x80 toward the opponent's bone 3 on the ground
    /// plane (the request taken).
    pub(crate) fn f_1384e0(&mut self, a0: u32) {
        let p = a0;
        let sp = frame(0x1384e0);
        let mut v1 = self.ram.r32(p + 0x13c);
        if v1 & 0x0006_0000 != 0 {
            self.ram.w32(p + 0x13c, v1 & 0xfffd_ffff);
            let other = self.ram.r32(self.ram.r32(p + 0x24) + 0x110) + 0xa0;
            let me = self.ram.r32(p + 0x110) + 0xa0;
            self.b138_sub4(sp, other, me);
            let obj = self.ram.r32(p + 0x110);
            self.f_1704c4(obj, sp);
            let obj = self.ram.r32(p + 0x110);
            self.f_16f7f4(obj);
            v1 = self.ram.r32(p + 0x13c);
        }
        if v1 & 0x80 != 0 {
            self.ram.w32(p + 0x13c, v1 & 0xffff_ff7f);
            let oobj = self.ram.r32(self.ram.r32(p + 0x24) + 0x110);
            let k = self.f_16e40c(oobj, 3);
            let oobj = self.ram.r32(self.ram.r32(p + 0x24) + 0x110);
            let bone = (k << 6).wrapping_add(self.ram.r32(oobj + 0x1c)).wrapping_add(0x30);
            let me = self.ram.r32(p + 0x110) + 0xa0;
            self.b138_sub4(sp + 0x10, bone, me);
            self.ram.w32(sp + 0x14, 0);
            let obj = self.ram.r32(p + 0x110);
            self.f_1704c4(obj, sp + 0x10);
            let obj = self.ram.r32(p + 0x110);
            self.f_16f7f4(obj);
        }
    }

    /// 0x13861c: the debug display of the fighter's position, direction, target direction and distances.
    pub(crate) fn f_13861c(&mut self, a0: u32) {
        let p = a0;
        let k = 0.005_493_164f32;
        let _ = self.f_1ea918(self.ram.rf32(p + 0x180));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x184));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x188));
        let _ = self.f_1ea918(self.ram.ri32(p + 0x190) as f32 * k);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x194) as f32 * k);
        self.f_10feb0(0x001f_e9d0);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x1a0) as f32 * k);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x1a4) as f32 * k);
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1a8));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1ac));
        self.f_10feb0(0x001f_ea00);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x198) as f32 * k);
        let _ = self.f_1ea918(self.ram.rf32(p + 0x19c));
        self.f_10feb0(0x001f_ea28);
    }

    /// 0x13875c: the debug display of the fighter's motion state (flags, walk, push, jump, vertical, roll, move).
    pub(crate) fn f_13875c(&mut self, a0: u32) {
        let p = a0;
        let k = 0.005_493_164f32;
        self.f_10feb0(0x0020_cc20);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x1b4) as f32 * k);
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1b8));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1bc));
        self.f_10feb0(0x001f_ea40);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x1d4) as f32 * k);
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1d8));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1dc));
        self.f_10feb0(0x001f_ea60);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x1c8) as f32 * k);
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1cc));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1d0));
        self.f_10feb0(0x001f_ea80);
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1c0));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1c4));
        self.f_10feb0(0x001f_eaa0);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x1e0) as f32 * k);
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1e4) * k);
        self.f_10feb0(0x001f_eab8);
        let _ = self.f_1ea918(self.ram.ri32(p + 0x210) as f32 * k);
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1f0));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1f4));
        let _ = self.f_1ea918(self.ram.rf32(p + 0x1f8));
        self.f_10feb0(0x001f_ead8);
    }

    /// 0x138928: the command reader's 64 slots (10 bytes each) cleared: their positions, counters and codes.
    pub(crate) fn f_138928(&mut self, a0: u32) {
        for k in 0..0x40u32 {
            let s = a0.wrapping_add(k * 10);
            self.ram.w16(s, 0);
            self.ram.w16(s + 2, 0);
            self.ram.w16(s + 4, 0);
        }
    }

    /// 0x138960: the fighter's command reader reset: the combo counters (0x7d2, 0x7d4), no command (0x7d6 -1), the
    /// slots cleared.
    pub(crate) fn f_138960(&mut self, a0: u32) {
        self.ram.w16(a0 + 0x7d4, 0);
        self.ram.w16(a0 + 0x7d2, 0);
        self.ram.w16(a0 + 0x7d6, 0xffff);
        self.f_138928(a0 + 0x508);
    }

    /// 0x13898c: the fighter's command list (0x788) set.
    pub(crate) fn f_13898c(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 0x788, a1);
    }

    /// 0x138994: the command reader's frame: every command of the fighter's list (0x788, programs in the motion file)
    /// stepped in its slot (0x508 + 10 each: position, counter, code, ...) against the current motion (0x234, or the
    /// last command's 0x792 entry) and the pad (0x36e.. held, pressed, ...); a completed command is queued in the
    /// 16-entry history (0x792 codes, 0x7b2 words, 0x7d4 its next index, 0x7d6 the last one); an end op clears all
    /// slots.
    pub(crate) fn f_138994(&mut self, a0: u32) {
        let p = a0;
        let mut s0 = p + 0x508;
        let mut fp: i32 = -1;
        let mut saved: u32 = 0;
        let mut s4 = self.ram.r32(p + 0x788);
        let mut s7 = false;
        // the program's s3 is not set before its first use when a sub-code is out of range (a register's leftover)
        let mut s3: u32 = 0;
        if s4 == 0 {
            return;
        }
        if self.ram.r32(p + 0x130) & 0x0004_0000 != 0 {
            return;
        }
        if self.ram.r32(p + 0x12c) & 0x40 == 0 && self.ram.ri16(p + 0x7d6) < 0 {
            self.ram.w16(p + 0x790, 0);
            self.ram.w16(p + 0x7d2, 0);
            self.ram.w16(p + 0x7d4, 0);
        }
        let v1 = self.ram.r32(p + 0x13c) & 0xfcff_ffff;
        self.ram.w32(p + 0x13c, v1);
        let k = self.ram.ri16(p + 0x7d6) as i32;
        let mut s5 = self.ram.ri16(p + 0x234) as i32;
        if k >= 0 {
            self.ram.w32(p + 0x13c, v1 | 0x0100_0000);
            s5 = self.ram.ri16(p.wrapping_add((k * 2) as u32) + 0x792) as i32;
        }
        let mut s2 = self.ram.r32(s4);
        let mut s6: i32 = 0;
        // after a slot: advance to the next slot and list entry, or count it only (the slot stays)
        #[derive(PartialEq)]
        enum Step {
            Next,
            Same,
        }
        if s2 != 0 {
            loop {
                let base = self.ram.r32(self.ram.r32(self.ram.r32(p + 0x1c) + 0x18) + 0x5c);
                s2 = s2.wrapping_add(base);
                let step = 'disp: loop {
                    let pc = self.ram.ri16(s0) as i32;
                    let at = s2.wrapping_add((pc * 2) as u32);
                    match self.ram.r16(at) {
                        0 => {
                            self.ram.w16(s0, 0);
                            s7 = true;
                            break 'disp Step::Next;
                        }
                        1 => {
                            if self.ram.ri32(p + 0x128) >= 0 {
                                self.ram.w16(s0, 0);
                                break 'disp Step::Next;
                            }
                            let w = self.ram.r16(at + 2) as i32;
                            let (mut a2, a1) = if w & 0x4000 != 0 { (1i32, (w & 0xfff) + 1) } else { (0, 1) };
                            if a2 >= a1 {
                                self.ram.w16(s0, 0);
                                break 'disp Step::Next;
                            }
                            let a3 = self.ram.ri16(s0) as i32;
                            loop {
                                let a0v = self.ram.ri16(s2.wrapping_add(((a2 + a3) * 2) as u32) + 2) as i32;
                                let skip = a0v & 0x1000 != 0 && (self.ram.ri16(p + 0x7d2) != self.ram.ri16(p + 0x7d4) || self.ram.r32(p + 0x12c) & 0x40 != 0);
                                if !skip && s5 == a0v & 0xfff {
                                    self.ram.w16(s0 + 4, a0v as u16);
                                    self.ram.w16(s0 + 6, 0xffff);
                                    self.ram.w16(s0 + 8, 0);
                                    let v = self.ram.r16(s0).wrapping_add(1).wrapping_add(a1 as u16);
                                    self.ram.w16(s0, v);
                                    self.ram.w16(s0 + 2, 0);
                                    break 'disp Step::Next;
                                }
                                a2 += 1;
                                if a2 >= a1 {
                                    self.ram.w16(s0, 0);
                                    break 'disp Step::Next;
                                }
                            }
                        }
                        2 => {
                            if self.ram.ri32(p + 0x128) >= 0 {
                                self.ram.w16(s0, 0);
                                break 'disp Step::Next;
                            }
                            if (self.ram.r16(s0 + 4) & 0xfff) as i32 != s5 {
                                self.ram.w16(s0, 0);
                                break 'disp Step::Next;
                            }
                            if self.ram.r16(s0 + 4) & 0x1000 != 0 {
                                if self.ram.ri16(p + 0x7d2) != self.ram.ri16(p + 0x7d4) {
                                    self.ram.w16(s0, 0);
                                    break 'disp Step::Next;
                                }
                                if self.ram.r32(p + 0x12c) & 0x40 != 0 {
                                    self.ram.w16(s0, 0);
                                    break 'disp Step::Next;
                                }
                            }
                            let v1 = self.ram.ri16(s0 + 6) as i32;
                            if v1 >= 0 && self.ram.ri16(p + 0x7d6) < 0 && v1 < self.ram.ri32(p + 0x278) {
                                break 'disp Step::Next;
                            }
                            let v = self.ram.r32(p + 0x13c) | 0x0200_0000;
                            self.ram.w32(p + 0x13c, v);
                            let pc = self.ram.ri16(s0) as i32;
                            let sub = self.ram.r16(s2.wrapping_add((pc * 2) as u32) + 4);
                            let h = |m: &Machine, o: u32| m.ram.r16(p + o) as u32;
                            match sub {
                                0 | 1 => s3 = h(self, 0x36e),
                                2 => s3 = h(self, 0x370),
                                3 => s3 = h(self, 0x374),
                                4 => s3 = h(self, 0x378),
                                5 => s3 = h(self, 0x376),
                                6 => s3 = (h(self, 0x36e) & 0xf000) | (h(self, 0x370) & 0xe8),
                                7 => {
                                    let v = h(self, 0x370) & 0xe8;
                                    s3 = h(self, 0x374);
                                    if v != 0xc0 && v != 0x88 {
                                        break 'disp Step::Next;
                                    }
                                }
                                8 => s3 = (h(self, 0x36e) & 0xf000) | (h(self, 0x374) & 0xe8),
                                9 => s3 = (h(self, 0x36e) & 0xf020) | (h(self, 0x370) & 0xc8),
                                _ => {}
                            }
                            if self.ram.r16(p + 0x12) & 0xf0 == 0 {
                                if self.f_13d6a0(p) == 0 {
                                    s3 &= 0xffdf;
                                }
                            }
                            let pc = self.ram.ri16(s0) as i32;
                            let a0p = s2.wrapping_add((pc * 2) as u32);
                            let a1v = self.ram.r16(s0);
                            if (self.ram.r16(a0p + 6) as u32 & s3) != self.ram.r16(a0p + 8) as u32 {
                                break 'disp Step::Next;
                            }
                            let cnt = self.ram.r16(s0 + 2).wrapping_add(1);
                            self.ram.w16(s0 + 2, cnt);
                            if (cnt as i16 as i32) < self.ram.r16(a0p + 2) as i32 {
                                break 'disp Step::Next;
                            }
                            self.ram.w16(s0, a1v.wrapping_add(5));
                            self.ram.w16(s0 + 2, 0);
                            continue 'disp;
                        }
                        3 => {
                            let a0v = self.ram.ri16(at + 2) as i32;
                            s7 = false;
                            if a0v & 0x2000 != 0 {
                                let n = self.ram.ri16(p + 0x7d4) as i32;
                                for a2 in 0..n.max(0) {
                                    if a0v & 0xfff == self.ram.ri16(p + 0x792 + (a2 * 2) as u32) as i32 {
                                        self.ram.w16(s0, 0);
                                        break 'disp Step::Next;
                                    }
                                }
                            }
                            fp = a0v & 0xfff;
                            saved = self.ram.ri16(s0 + 8) as i32 as u32;
                            self.ram.w16(s0 + 4, fp as u16);
                            self.ram.w16(s0 + 6, 0xffff);
                            self.ram.w16(s0 + 8, 0);
                            let v = self.ram.r16(s0).wrapping_add(2);
                            self.ram.w16(s0, v);
                            self.ram.w16(s0 + 2, 0);
                            if self.ram.r16(s2.wrapping_add((v as i16 as i32 * 2) as u32)) == 0 {
                                break 'disp Step::Same;
                            }
                            break 'disp Step::Next;
                        }
                        4 => {
                            let a0v = self.ram.r16(s0);
                            let w = s2.wrapping_add((self.ram.ri16(s0) as i32 * 2) as u32);
                            let x = (self.ram.r16(w + 2) as u32) << 8;
                            self.ram.w16(s0 + 6, x as u16);
                            let y = (self.ram.r16(w + 4) as u32) << 8;
                            self.ram.w16(s0 + 8, y as u16);
                            self.ram.w16(s0, a0v.wrapping_add(3));
                            self.ram.w16(s0 + 2, 0);
                            break 'disp Step::Next;
                        }
                        _ => break 'disp Step::Next,
                    }
                };
                if step == Step::Next {
                    s4 = s4.wrapping_add(4);
                    s0 = s0.wrapping_add(10);
                }
                s6 += 1;
                if s6 >= 0x40 {
                    break;
                }
                s2 = self.ram.r32(s4);
                if s2 == 0 {
                    break;
                }
            }
        }
        if s7 {
            for k in 0..0x40u32 {
                self.ram.w16(p + 0x508 + k * 10, 0);
            }
        }
        if fp < 0 {
            return;
        }
        if self.ram.r32(p + 0x12c) & 0x40 == 0 && self.ram.ri16(p + 0x7d6) < 0 {
            let v = self.ram.r16(p + 0x280);
            self.ram.w16(p + 0x790, v);
        }
        let i = self.ram.ri16(p + 0x7d4) as i32;
        self.ram.w16(p.wrapping_add((i * 2) as u32) + 0x792, fp as u16);
        let i = self.ram.ri16(p + 0x7d4) as i32;
        self.ram.w16(p.wrapping_add((i * 2) as u32) + 0x7b2, saved as u16);
        let v = self.ram.r16(p + 0x7d4);
        self.ram.w16(p + 0x7d6, v);
        let v = v as i16 as i32;
        let a = v + 1;
        let q = if a > -1 { a } else { v + 0x10 };
        self.ram.w16(p + 0x7d4, (a - ((q >> 4) << 4)) as u16);
    }

    /// 0x138f20: the debug display of the command reader (combo counters, power, the last command, the history).
    pub(crate) fn f_138f20(&mut self, a0: u32) {
        let p = a0;
        self.f_10feb0(0x001f_eb28);
        self.f_10feb0(0x001f_eb48);
        if self.ram.r32(p + 0x12c) & 0x40 != 0 {
            self.f_10feb0(0x0020_cc28);
            let mut k = 0i32;
            while k < self.ram.ri16(p + 0x7d4) as i32 {
                self.f_10feb0(0x0020_cc30);
                k += 1;
            }
            self.f_10feb0(0x0020_cc38);
        }
        self.f_10feb0(0x0020_cc40);
    }

    /// 0x138ff8: whether the fighter a0 throws the opponent a1 now: 0 no throw (not ready, a throw flag 0x7d8 not
    /// met), 1 the throw takes (the opponent's state fits the throw's kind), -1 a throw attempt that misses (out of
    /// reach 0x7e0 or angle, or the opponent cannot be thrown).
    pub(crate) fn f_138ff8(&mut self, a0: u32, a1: u32) -> u32 {
        let (s0, s1) = (a0, a1);
        let r = |m: &Machine, a: u32| m.ram.r32(a);
        if self.ram.ri16(s0 + 0x7dc) < 0 || r(self, s0 + 0x7d8) == 0 {
            return 0;
        }
        if self.ram.ri32(s0 + 0x2a4) > 0 {
            return 0;
        }
        if self.ram.r16(s0 + 0x370) & 8 == 0 && self.ram.r16(s0 + 0x36e) & 8 != 0 {
            return 0;
        }
        if self.ram.r64(s1 + 0x128) & 0x0004_0000_1000_0000 == 0x1000_0000 && r(self, s1 + 0x134) & 0x8000 == 0 {
            return 0;
        }
        if r(self, s0 + 0x128) & 0x0104_0000 != 0 {
            return 0;
        }
        if r(self, s0 + 0x12c) & 0x40 != 0 {
            return 0;
        }
        if r(self, s0 + 0x7d8) & 0x100 != 0 {
            let obj = r(self, s0 + 0x110);
            let k = self.f_16e40c(obj, 3);
            let m = r(self, r(self, s0 + 0x110) + 0x1c);
            let y = self.ram.rf32((k << 6).wrapping_add(m) + 0x34);
            if y as f64 > dconst(self, 0x001f_ebd0) {
                return 0;
            }
            let obj = r(self, s0 + 0x110);
            let k = self.f_16e40c(obj, 3);
            let m = r(self, r(self, s1 + 0x110) + 0x1c);
            let y = self.ram.rf32((k << 6).wrapping_add(m) + 0x34);
            if y as f64 > dconst(self, 0x001f_ebd8) {
                return 0;
            }
            let f1 = self.ram.rf32(s0 + 0x1ac);
            let f0 = if f1 < 0.0 { -f1 } else { self.ram.rf32(s0 + 0x1ac) };
            if self.ram.rf32(s0 + 0x7e0) < f0 {
                return 0;
            }
            if r(self, s0 + 0x12c) & 0x80 == 0 {
                return 0;
            }
            if r(self, s0 + 0x128) & 0x1000 == 0 {
                return 0;
            }
            if r(self, s0 + 0x128) & 0x4000 != 0 {
                return 0;
            }
        }
        if r(self, s0 + 0x7d8) & 0x80 != 0 && r(self, s0 + 0x128) & 0x1800 != 0 {
            return 0;
        }
        if r(self, s0 + 0x128) & 0xa000_0000 == 0xa000_0000 {
            return 0;
        }
        if r(self, s0 + 0x12c) & 0x4000 == 0 {
            return 0;
        }
        if r(self, s1 + 0x2a8) != 0 {
            return u32::MAX;
        }
        if r(self, s1 + 0x130) & 0x4000_0000 != 0 {
            return u32::MAX;
        }
        let check = r(self, s1 + 0x12c) & 0x0040_0000 == 0 || r(self, s1 + 0x128) & 0x8008_0000 == 0x8008_0000;
        if check && self.ram.ri32(s1 + 0x128) < 0 && r(self, s1 + 0x134) & 0x8000 == 0 && self.ram.ri32(s1 + 0x278) <= 0 {
            return u32::MAX;
        }
        let obj = r(self, s0 + 0x110);
        let k = self.f_16e40c(obj, 6);
        let m = r(self, r(self, s0 + 0x110) + 0x1c);
        let pos = self.ram.rv4((k << 6).wrapping_add(m) + 0x30);
        let oobj = r(self, s1 + 0x110);
        let k = self.f_16e40c(oobj, 6);
        let m = r(self, oobj + 0x1c);
        let mut f20 = self.b138_dist(pos, (k << 6).wrapping_add(m) + 0x30);
        let k = self.f_16e40c(oobj, 3);
        let m = r(self, r(self, s1 + 0x110) + 0x1c);
        let f0 = self.b138_dist(pos, (k << 6).wrapping_add(m) + 0x30);
        if f0 < f20 {
            f20 = f0;
        }
        if self.ram.rf32(s0 + 0x7e0) < f20 {
            return u32::MAX;
        }
        if r(self, s0 + 0x1a0).wrapping_add(0xaaa) >= 0x1555 {
            return u32::MAX;
        }
        let ok = r(self, s0 + 0x7d8) & 0x1000 != 0 && r(self, s1 + 0x12c) & 0x0040_0000 == 0;
        if !ok {
            if r(self, s0 + 0x7d8) & 0x2000 == 0 {
                return u32::MAX;
            }
            if r(self, s1 + 0x12c) & 0x0040_0000 == 0 {
                return u32::MAX;
            }
        }
        if r(self, s0 + 0x7d8) & 0x200 != 0 {
            if r(self, s1 + 0x12c) & 0x0004_0000 != 0 {
                return u32::MAX;
            }
            if r(self, s1 + 0x128) & 1 != 0 {
                return 1;
            }
        }
        if r(self, s0 + 0x7d8) & 0x400 != 0 {
            if r(self, s1 + 0x12c) & 0x0004_0000 != 0 {
                return u32::MAX;
            }
            if r(self, s1 + 0x128) & 0x30 != 0 {
                return 1;
            }
        }
        if r(self, s0 + 0x7d8) & 0x800 != 0 && r(self, s1 + 0x12c) & 0x0004_0000 != 0 {
            return 1;
        }
        u32::MAX
    }

    /// 0x139438: the two fighters' throws settled once a frame (0x200 marks both done): a throw already taken
    /// (0x7d8 0x8000) or one each fighter's 0x138ff8 gives now (both at once cancel out); a taken throw flags the
    /// thrower (0x13c 0x400000), the thrown (0x13c 0x800000, the throw's code to 0x7e6) and restarts both motions;
    /// otherwise a throw escape while held (0x128 0x40000000 against 0x100000: the pad mashed down 0x2ac / 0x2b0)
    /// breaks the hold for both (0x13c 0x4000000).
    pub(crate) fn f_139438(&mut self, a0: u32) {
        let s0 = a0;
        let s1 = self.ram.r32(s0 + 0x24);
        if s1 == 0 {
            return;
        }
        if self.ram.r32(s1 + 0x110) == 0 {
            return;
        }
        let v1 = self.ram.r32(s0);
        if v1 & 0x200 != 0 {
            return;
        }
        if self.ram.r32(s1) & 0x200 != 0 {
            return;
        }
        self.ram.w32(s0, v1 | 0x200);
        let v = self.ram.r32(s1) | 0x200;
        self.ram.w32(s1, v);
        let or = |m: &mut Machine, a: u32, v: u32| {
            let x = m.ram.r32(a) | v;
            m.ram.w32(a, x);
        };
        // the thrower t takes its throw on the thrown u
        let take = |m: &mut Machine, t: u32, u: u32| {
            or(m, t + 0x13c, 0x0040_0000);
            or(m, u + 0x13c, 0x0080_0000);
            let c = m.ram.r16(t + 0x7dc);
            m.ram.w16(u + 0x7e6, c);
        };
        if self.ram.r32(s0 + 0x7d8) & 0x8000 != 0 {
            self.ram.w32(s0 + 0x7d8, 0);
            take(self, s0, s1);
            or(self, s1 + 0x130, 0x1000_0000);
            let x = self.ram.r32(s0 + 0x114);
            self.f_1775c8(x);
            let y = self.ram.r32(s1 + 0x114);
            self.f_1775c8(y);
            return;
        }
        if self.ram.r32(s1 + 0x7d8) & 0x8000 != 0 {
            self.ram.w32(s1 + 0x7d8, 0);
            take(self, s1, s0);
            or(self, s0 + 0x130, 0x1000_0000);
            let x = self.ram.r32(s0 + 0x114);
            self.f_1775c8(x);
            let y = self.ram.r32(s1 + 0x114);
            self.f_1775c8(y);
            return;
        }
        if self.ram.r32(s0 + 0x130) & 0x0001_0000 != 0 {
            return;
        }
        if self.ram.r32(s0 + 0x128) & 0x4010_0000 == 0 && self.ram.r32(s1 + 0x128) & 0x4010_0000 == 0 {
            if self.ram.r32(s0 + 0x12c) & 0x0600_0000 != 0 {
                return;
            }
            if self.ram.r32(s1 + 0x12c) & 0x0600_0000 != 0 {
                return;
            }
            let s2 = self.f_138ff8(s0, s1);
            let s3 = self.f_138ff8(s1, s0);
            if s2 | s3 == 0 {
                return;
            }
            if s2 == s3 {
                if self.ram.r32(s0 + 0x7d8) & 0x4000 != 0 {
                    or(self, s0 + 0x13c, 0x0060_0000);
                }
                if self.ram.r32(s1 + 0x7d8) & 0x4000 != 0 {
                    or(self, s1 + 0x13c, 0x0060_0000);
                }
                self.ram.w32(s0 + 0x7d8, 0);
                self.ram.w32(s1 + 0x7d8, 0);
                return;
            }
            if s2 == u32::MAX {
                if self.ram.r32(s0 + 0x7d8) & 0x4000 != 0 {
                    or(self, s0 + 0x13c, 0x0060_0000);
                }
                self.ram.w32(s0 + 0x7d8, 0);
            } else if s2 == 1 {
                take(self, s0, s1);
                self.ram.w32(s0 + 0x7d8, 0);
                let x = self.ram.r32(s0 + 0x114);
                self.f_1775c8(x);
                let y = self.ram.r32(s1 + 0x114);
                self.f_1775c8(y);
            }
            if s3 == u32::MAX {
                if self.ram.r32(s1 + 0x7d8) & 0x4000 != 0 {
                    or(self, s1 + 0x13c, 0x0060_0000);
                }
                self.ram.w32(s1 + 0x7d8, 0);
            } else if s3 == 1 {
                take(self, s1, s0);
                self.ram.w32(s1 + 0x7d8, 0);
                let x = self.ram.r32(s0 + 0x114);
                self.f_1775c8(x);
                let y = self.ram.r32(s1 + 0x114);
                self.f_1775c8(y);
            }
            return;
        }
        // the held fighter h mashing out of the hold of g: 0 still held, 1 escaped
        let escape = |m: &mut Machine, h: u32| -> bool {
            if m.ram.r16(h + 0x370) & 0xf0e8 != 0 {
                let v = m.ram.r32(h + 0x2ac).wrapping_sub(1);
                m.ram.w32(h + 0x2ac, v);
            }
            if m.ram.r16(h + 0x374) & 0xc0 == 0xc0 && m.ram.r16(h + 0x370) & 0xc0 != 0 {
                m.ram.w32(h + 0x2ac, 0);
                return true;
            }
            if m.ram.r16(h + 0x374) & 0x88 == 0x88 && m.ram.r16(h + 0x370) & 0x88 != 0 {
                m.ram.w32(h + 0x2ac, 0);
                return true;
            }
            if m.ram.ri32(h + 0x2ac) >= -3 {
                return false;
            }
            m.ram.w32(h + 0x2ac, 0);
            true
        };
        if self.ram.r32(s0 + 0x128) & 0x4000_0000 != 0 && self.ram.r32(s1 + 0x128) & 0x0010_0000 != 0 && self.ram.ri32(s1 + 0x2b0) > 0 {
            if !escape(self, s1) {
                return;
            }
            self.ram.w32(s1 + 0x2b0, 0);
            or(self, s0 + 0x13c, 0x0400_0000);
            or(self, s1 + 0x13c, 0x0400_0000);
            return;
        }
        if self.ram.r32(s1 + 0x128) & 0x4000_0000 == 0 {
            return;
        }
        if self.ram.r32(s0 + 0x128) & 0x0010_0000 == 0 {
            return;
        }
        if self.ram.ri32(s0 + 0x2b0) <= 0 {
            return;
        }
        if !escape(self, s0) {
            return;
        }
        self.ram.w32(s0 + 0x2b0, 0);
        or(self, s1 + 0x13c, 0x0400_0000);
        or(self, s0 + 0x13c, 0x0400_0000);
    }

    /// 0x1398b0: the fighter's CPU brain started when it is not human (0 bit 4): the AI script named after the
    /// fighter's character (0xe) started at priority 0x11, its data (0x28) given the fighter and a random seed;
    /// a demo fighter (0xa) marked (0 bit 2).
    pub(crate) fn f_1398b0(&mut self, a0: u32) {
        let s0 = a0;
        if self.ram.r32(s0) & 4 == 0 {
            let sp = frame(0x1398b0);
            let c = self.ram.ri16(s0 + 0xe) as i32 as u32;
            self.f_1c0b78(sp, 1, c, 0, 0xa, 0x0020_cc48);
            let t = self.f_149ce0(sp, 0x11, 0);
            if t == 0 {
                return;
            }
            let d = self.ram.r32(t + 0x18);
            self.ram.w32(d + 0x68, s0);
            let d = self.ram.r32(self.ram.r32(t + 0x18) + 0x50);
            self.ram.w32(s0 + 0x28, d);
            let r = self.f_1ebc38();
            let v1 = self.ram.r32(s0 + 0x28);
            self.ram.wi32(v1 + 0x10, (r as i32) >> 8);
        }
        if self.ram.ri16(s0 + 0xa) != 0 {
            let v = self.ram.r32(s0) | 2;
            self.ram.w32(s0, v);
        }
    }

    /// 0x139964: the fighter's pad bits this frame: the player's pad (0x1f4c30 + 0x40 * pad 0xc, its 0xa) or, for a
    /// CPU fighter, its brain's (0x28 + 0x14; 0 for a demo fighter not marked yet). The result is used by the caller
    /// (the generated signature had none: it returns the halfword in v0).
    pub(crate) fn f_139964(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = (a1, a2);
        let brain = self.ram.r32(a0 + 0x28);
        if brain == 0 {
            let pad = 0x001f_4c30u32.wrapping_add(((self.ram.ri16(a0 + 0xc) as i32) << 6) as u32);
            return self.ram.r16(pad + 0xa) as u32;
        }
        if self.ram.ri16(a0 + 0xa) != 0 && self.ram.r32(a0) & 2 == 0 {
            return 0;
        }
        self.ram.r16(self.ram.r32(a0 + 0x28) + 0x14) as u32
    }

    /// 0x1399b4: nothing (an empty function of the program).
    pub(crate) fn f_1399b4(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = (a0, a1, a2);
    }

    /// The knock-back's common start: the push falloff (0x1dc 0.9375), no push speed, the fall acceleration (0x1c4
    /// 0.48828125).
    fn b138_knock_start(&mut self, a1: u32) {
        self.ram.w32(a1 + 0x1dc, 0x3f70_0000);
        self.ram.w32(a1 + 0x1d8, 0);
        self.ram.w32(a1 + 0x1c4, 0x3efa_0000);
    }

    /// 0x139a78: the knock-back of a launching hit from a0 on a1: the launch angle from the hit's angle (0x284) and
    /// the combo count (0x14c), the vertical (0x1c0) and horizontal (0x1cc) speeds scaled by the victim's weight
    /// (0x81c); a beast's launcher (0x12 0xf0) with 0x134 0x480000 launches higher.
    pub(crate) fn f_139a78(&mut self, a0: u32, a1: u32) {
        let (s2, s1) = (a0, a1);
        let mut a = self.ram.ri32(s2 + 0x284);
        if a < 0 {
            a = a.wrapping_neg();
        }
        let a = (a & 0xffff).wrapping_mul(6) / 8 + 0x2000;
        let a = a.wrapping_mul(0x41 - self.ram.ri16(s2 + 0x14c) as i32) / 64;
        self.b138_knock_start(s1);
        let s0 = (a + 2) >> 2;
        let t = self.ram.r32(SIN_TABLE);
        let c = self.ram.rf32(t.wrapping_add(((s0.wrapping_add(0x1000) as u32) & 0x3fff) * 4));
        let v = (c as f64 * dconst(self, 0x001f_ec50)) as f32;
        self.ram.wf32(s1 + 0x1c0, v);
        let t = self.ram.r32(SIN_TABLE);
        let s = self.ram.rf32(t.wrapping_add((s0 as u32 & 0x3fff) * 4));
        let v = (-s as f64 * dconst(self, 0x001f_ec58)) as f32;
        self.ram.wf32(s1 + 0x1cc, v);
        if self.ram.r16(s2 + 0x12) & 0xf0 != 0 && self.ram.r32(s2 + 0x134) & 0x0048_0000 != 0 {
            let v = self.ram.rf32(s1 + 0x1c0) * 320.0 * 0.003_906_25;
            self.ram.wf32(s1 + 0x1c0, v);
        }
        let f0 = self.ram.rf32(s1 + 0x1c0) * 4800.0;
        let f1 = self.ram.ri32(s1 + 0x81c).wrapping_add(4000) as f32;
        self.ram.wf32(s1 + 0x1c0, f0 / f1);
        let f0 = self.ram.rf32(s1 + 0x1cc) * 4800.0;
        self.ram.wf32(s1 + 0x1cc, f0 / f1);
    }

    /// 0x139c28: the knock-back of a straight-up launch from a0 on a1: the vertical speed only (0x1c0, from the hit's
    /// angle and the combo count, by the victim's weight), no horizontal speed.
    pub(crate) fn f_139c28(&mut self, a0: u32, a1: u32) {
        let mut a = self.ram.ri32(a0 + 0x284);
        if a < 0 {
            a = a.wrapping_neg();
        }
        let a = ((a & 0xffff) >> 1) + 0x4000;
        let a = a.wrapping_mul(0x41 - self.ram.ri16(a0 + 0x14c) as i32) / 64;
        self.b138_knock_start(a1);
        let i = (((a + 2) >> 2).wrapping_add(0x1000) as u32) & 0x3fff;
        let t = self.ram.r32(SIN_TABLE);
        let c = self.ram.rf32(t.wrapping_add(i * 4));
        let f0 = (c as f64 * 6.25) as f32 * 4800.0;
        let f1 = self.ram.ri32(a1 + 0x81c).wrapping_add(4000) as f32;
        self.ram.wf32(a1 + 0x1c0, f0 / f1);
        self.ram.w32(a1 + 0x1cc, 0);
    }

    /// 0x139d20: the knock-back of a blow-away from a0 on a1: a low arc (from the hit's angle) with a strong
    /// horizontal speed (less 25 when the attacker is a beast), by the victim's weight.
    pub(crate) fn f_139d20(&mut self, a0: u32, a1: u32) {
        let (s1, s2) = (a0, a1);
        let mut a = self.ram.ri32(s1 + 0x284);
        if a < 0 {
            a = a.wrapping_neg();
        }
        let a = (a & 0xffff) / 4;
        self.b138_knock_start(s2);
        let s0 = (a + 0x3002) >> 2;
        let t = self.ram.r32(SIN_TABLE);
        let c = self.ram.rf32(t.wrapping_add(((s0.wrapping_add(0x1000) as u32) & 0x3fff) * 4));
        self.ram.wf32(s2 + 0x1c0, (c as f64 * 12.5) as f32);
        let t = self.ram.r32(SIN_TABLE);
        let s = self.ram.rf32(t.wrapping_add((s0 << 2) as u32));
        let f0 = (-s as f64 * 25.0) as f32;
        self.ram.wf32(s2 + 0x1cc, f0);
        if self.ram.r16(s1 + 0x12) & 0xf0 != 0 {
            self.ram.wf32(s2 + 0x1cc, (f0 as f64 - 25.0) as f32);
        }
        let f0 = self.ram.rf32(s2 + 0x1c0) * 4800.0;
        let f1 = self.ram.ri32(s2 + 0x81c).wrapping_add(4000) as f32;
        self.ram.wf32(s2 + 0x1c0, f0 / f1);
        let f0 = self.ram.rf32(s2 + 0x1cc) * 4800.0;
        self.ram.wf32(s2 + 0x1cc, f0 / f1);
    }

    /// 0x139e98: the knock-back of a light knock-down from a0 on a1: a low arc from the hit's angle, by the victim's
    /// weight.
    pub(crate) fn f_139e98(&mut self, a0: u32, a1: u32) {
        let s1 = a1;
        let mut a = self.ram.ri32(a0 + 0x284);
        if a < 0 {
            a = a.wrapping_neg();
        }
        let a = (a & 0xffff) / 4;
        self.b138_knock_start(s1);
        let s0 = (a + 2) >> 2;
        let t = self.ram.r32(SIN_TABLE);
        let c = self.ram.rf32(t.wrapping_add(((s0.wrapping_add(0x1000) as u32) & 0x3fff) * 4));
        self.ram.wf32(s1 + 0x1c0, (c as f64 * 12.5) as f32);
        let t = self.ram.r32(SIN_TABLE);
        let s = self.ram.rf32(t.wrapping_add((s0 << 2) as u32));
        let f0 = (-s as f64 * 12.5) as f32;
        let f1 = self.ram.rf32(s1 + 0x1c0) * 4800.0;
        let f2 = self.ram.ri32(s1 + 0x81c).wrapping_add(4000) as f32;
        self.ram.wf32(s1 + 0x1c0, f1 / f2);
        self.ram.wf32(s1 + 0x1cc, f0 * 4800.0 / f2);
    }

    /// 0x139fc0: the side a hit from a0 lands on a1: 8 front / 4 back (by the angle between a1's facing and the
    /// hit's direction, 0x194 + 0x1a0 or 0x27c), | 1 straight on, | 2 from behind.
    pub(crate) fn f_139fc0(&mut self, a0: u32, a1: u32) -> u32 {
        let d = if self.ram.r32(a0 + 0x284) == 0 { self.ram.r32(a0 + 0x1a0) } else { self.ram.r32(a0 + 0x27c) };
        let h = self.ram.r32(a1 + 0x194).wrapping_sub(self.ram.r32(a0 + 0x194).wrapping_add(d)).wrapping_sub(0x8000);
        let a = h as u16 as i16 as i32;
        let mut r: u32 = if a < 0 { 4 } else { 8 };
        let abs = a.wrapping_abs();
        if abs < 0x1555 {
            r |= 1;
        } else if abs >= 0x4e39 {
            r |= 2;
        }
        r
    }

    /// 0x13a044: the hit's strength scale (0x80 = 1) from a0 on a1: a counter hit (a1 attacking with a move in
    /// progress) 0x99 and flagged (0x138 0x8000000); a low hit on a jumping guard doubles; a stunned or crouching
    /// victim takes 0x99 / 0x80 more.
    pub(crate) fn f_13a044(&mut self, a0: u32, a1: u32) -> u32 {
        let a2 = self.ram.r32(a0 + 0x134);
        let mut s: i32 = 0x80;
        if self.ram.ri32(a1 + 0x128) < 0 {
            let counter = if self.ram.r32(a1 + 0x274) != 0 {
                s = 0x99;
                true
            } else if self.ram.r32(a1 + 0x270) != 0 {
                s = s * 0x99 / 128;
                true
            } else {
                false
            };
            if counter {
                let v = self.ram.r32(a1 + 0x138) | 0x0800_0000;
                self.ram.w32(a1 + 0x138, v);
            }
        }
        let v1 = self.ram.r32(a1 + 0x128);
        if v1 & 0x20 != 0 && a2 & 0x40 != 0 && v1 & 0x10 == 0 {
            return (s << 1) as u32;
        }
        if self.ram.r32(a1 + 0x138) & 2 != 0 || self.ram.r32(a1 + 0x128) & 8 != 0 || self.ram.r32(a1 + 0x128) == 0x402 {
            return (s.wrapping_mul(0x99) / 128) as u32;
        }
        s as u32
    }

    /// 0x13a130: whether a0's attack can hit a1 by height: no attack (0x288 none, 0x144 / 0x148 -1, a1 0x130 bit 2,
    /// a beast's form-3 0x1000000) 0; a high attack (0x134 0x80) misses a crouch, a mid (0x40) a ducking (0x4000),
    /// a low (0x100) a jump (0x10 / 0x20); else 1.
    pub(crate) fn f_13a130(&mut self, a0: u32, a1: u32) -> u32 {
        let v = self.ram.ri16(a0 + 0x12) as i32;
        if v / 16 == 3 && self.ram.r32(a0 + 0x128) & 0x0100_0000 != 0 {
            return 0;
        }
        if self.ram.r32(a0 + 0x288) == 0 || self.ram.ri32(a0 + 0x144) == -1 || self.ram.ri32(a1 + 0x148) == -1 || self.ram.r32(a1 + 0x130) & 4 != 0 {
            return 0;
        }
        let a = self.ram.r32(a0 + 0x134);
        let v1 = self.ram.r32(a1 + 0x128);
        if a & 0x80 != 0 {
            return (v1 & 0x30 != 0x20) as u32;
        }
        if a & 0x40 != 0 {
            return (v1 & 0x4000 == 0) as u32;
        }
        if a & 0x100 != 0 {
            if v1 & 0x10 != 0 {
                return 0;
            }
            if v1 & 0x20 != 0 {
                return 0;
            }
        }
        1
    }

    /// 0x13a5f4: the fighter's 20 hit spheres (0x150 + 0x3c, 0x40 each) moved with its bones: each active one's
    /// previous position kept (0x20), its new one (0x30) its offset (0x10) through its bone's matrix, or for a
    /// stretched sphere (0x20000000) between two bones (0xc and the sphere's own) by its weight (0x3c).
    pub(crate) fn f_13a5f4(&mut self, a0: u32) {
        let s4 = a0;
        let v1 = self.ram.r32(s4 + 0x114);
        let s1 = self.ram.r32(s4 + 0x110);
        let s3 = if self.ram.r32(v1) & 4 != 0 { self.ram.r32(v1 + 0x2c) } else { self.ram.r32(self.ram.r32(s4 + 0x114) + 0x28) };
        for s2 in 0..0x14u32 {
            let s0 = (s2 << 6).wrapping_add(self.ram.r32(self.ram.r32(s4 + 0x150) + 0x3c));
            if self.ram.r32(s0) & 3 != 0 {
                continue;
            }
            let n = self.ram.ri16(s3) as i32;
            let v1 = self.ram.ri32(s0 + 8);
            let bone = if v1 < n { self.ram.ri16(s3.wrapping_add((v1 * 2) as u32) + 2) as i32 as u32 } else { self.ram.r32(s0 + 8) };
            let a1 = self.f_16e40c(s1, bone);
            if (a1 as i32) < 0 {
                continue;
            }
            let v = self.ram.rf32(s0 + 0x30);
            self.ram.wf32(s0 + 0x20, v);
            let v = self.ram.rf32(s0 + 0x34);
            self.ram.wf32(s0 + 0x24, v);
            let v = self.ram.rf32(s0 + 0x38);
            self.ram.wf32(s0 + 0x28, v);
            let mut off = self.ram.rv4(s0 + 0x10);
            off[3] = 1.0;
            if self.ram.r32(s0) & 0x2000_0000 != 0 {
                let f0 = self.ram.rf32(s0 + 0x3c);
                let m = (self.ram.r32(s0 + 0xc) << 6).wrapping_add(self.ram.r32(s1 + 0x1c));
                let pa = self.b138_mat_vec(m, off);
                let m = (a1 << 6).wrapping_add(self.ram.r32(s1 + 0x1c));
                let pb = self.b138_mat_vec(m, off);
                let w = 1.0 - f0;
                let o = [pb[0] * f0 + pa[0] * w, pb[1] * f0 + pa[1] * w, pb[2] * f0 + pa[2] * w, pb[3]];
                self.ram.wv4(s0 + 0x30, o);
                self.ram.wf32(s0 + 0x3c, f0);
            } else {
                let m = (a1 << 6).wrapping_add(self.ram.r32(s1 + 0x1c));
                let o = self.b138_mat_vec(m, off);
                self.ram.wv4(s0 + 0x30, o);
            }
        }
    }

    /// 0x13a7ec: the centre of a fighter's active hit spheres (a0: its sphere set, 0x34 count, 0x3c spheres; the
    /// spheres with a positive radius 0x1c, their bone position at 0x4 + 0x30) written to a1. (The program also gives
    /// 1 / count in f0; no caller reads it.)
    pub(crate) fn f_13a7ec(&mut self, a0: u32, a1: u32) {
        self.ram.wv4(a1, [0.0; 4]);
        let n = self.ram.ri32(a0 + 0x34);
        let mut f1 = 0.0f32;
        if n > 0 {
            let a3 = self.ram.r32(a0 + 0x3c);
            for a2 in 0..n as u32 {
                let v1 = (a2 << 6).wrapping_add(a3);
                if self.ram.r32(v1) & 3 != 0 {
                    continue;
                }
                if 0.0 < self.ram.rf32(v1 + 0x1c) {
                    let a = self.ram.rv4(a1);
                    let b = self.ram.rv4(self.ram.r32(v1 + 4) + 0x30);
                    self.ram.wv4(a1, [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]);
                    f1 += 1.0;
                }
            }
        }
        let f0 = super::ps2_div(1.0, f1);
        let a = self.ram.rv4(a1);
        self.ram.wv4(a1, [a[0] * f0, a[1] * f0, a[2] * f0, a[3] * f0]);
    }

    /// 0x13a8a4: whether a0's attack spheres hit a1 (a1's body 0x154): 1 a hit, the hit's point to a2 (halfway
    /// between the sphere's last two positions, then halfway to a1's body centre); 4 a guard-crush through a1's
    /// guard (a sphere of negative radius against the distance 0x1a8, a1's position 0x180 to a2); 0 no hit. A
    /// guarding or thrown a1 is hit only by an unblockable attack (0x134 0x1000).
    pub(crate) fn f_13a8a4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let (s2, s3, s4) = (a0, a1, a2);
        let v1 = self.ram.r32(s3 + 0x128);
        let guarded = if v1 & 0x0004_0000 != 0 {
            true
        } else if v1 & 0x0003_0000 == 0 || v1 & 0x0800_0000 != 0 {
            false
        } else {
            self.ram.r64(s3 + 0x128) & 0x8000_0080_0000_0000 != 0x80_0000_0000
        };
        if guarded && self.ram.r32(s2 + 0x134) & 0x1000 == 0 {
            return 0;
        }
        let mut a0r = self.ram.r32(s2 + 0x150);
        let mut s1: i32 = 0;
        while s1 < self.ram.ri32(a0r + 0x34) {
            let s0 = ((s1 as u32) << 6).wrapping_add(self.ram.r32(a0r + 0x3c));
            if self.ram.r32(s0) & 3 == 0 {
                let f1 = self.ram.rf32(s0 + 0x2c);
                if f1 < 0.0 {
                    if self.ram.r32(s3 + 0x12c) & 0x0004_0080 == 0 && self.ram.rf32(s2 + 0x1a8) < -f1 {
                        self.ram.copy(s4, s3 + 0x180, 16);
                        return 4;
                    }
                } else {
                    let body = self.ram.r32(s3 + 0x154);
                    let set = self.ram.r32(s2 + 0x150);
                    if self.f_1272b0(body, set, s0) != 0 {
                        let half = |a: [f32; 4], b: [f32; 4]| {
                            let t = 0.5f32;
                            let w = 1.0 - t;
                            [a[0] * t + b[0] * w, a[1] * t + b[1] * w, a[2] * t + b[2] * w, a[3] * t + b[3] * w]
                        };
                        let p = half(self.ram.rv4(s0 + 0x20), self.ram.rv4(s0 + 0x30));
                        self.ram.wv4(s4, p);
                        let sp = frame(0x13a8a4);
                        let body = self.ram.r32(s3 + 0x154);
                        self.f_13a7ec(body, sp);
                        let p = half(self.ram.rv4(s4), self.ram.rv4(sp));
                        self.ram.wv4(s4, p);
                        self.ram.wf32(s4 + 0xc, 1.0);
                        return 1;
                    }
                }
            }
            s1 += 1;
            a0r = self.ram.r32(s2 + 0x150);
        }
        0
    }

    /// 0x13aab4: a hit from a0 lands on a1 (a2 the hit's strength scale, a3 the hit kind, 4 a guard-crush; a4 the hit
    /// point): the damage (0x280) and stun (0x288) scaled; a guarded hit (a1 guarding the attack's height) pushes
    /// back, chips, and sets the guard stun (0x294); a clean hit scales by the combo count (0x14c), the attacker's
    /// power (0x824) and the victim's defence (0x828), sets the damage (0x258), the hit stun (0x29c, 0x2a0), the
    /// reaction (a1's 0x138 flags: launch, blow-away, knock-down, ...), the gauges (0x268) and the knock-back, and
    /// starts the victim's reaction motion; a1's 0x12c gets the guard flags, a0's 0x12c what happened (8 hit, 0x20
    /// guarded).
    pub(crate) fn f_13aab4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let (s4, s2, s7) = (a0, a1, a4);
        let a2 = a2 as i32;
        self.ram.wi32(s4 + 0x144, -1);
        let mut s1 = self.ram.r32(s2 + 0x138);
        let mut s5 = self.ram.r32(s4 + 0x134);
        let mode = self.ram.r32(0x0020_d5f0);
        if mode != 0 && mode == 4 {
            s5 |= 0x0020_0020;
        }
        if a3 == 4 {
            let d = self.ram.ri32(s4 + 0x280) as f64;
            let k = dconst(self, 0x001f_ec60) - self.ram.rf32(s4 + 0x1a8) as f64;
            let v = (d * k / dconst(self, 0x001f_ec68)) as i32;
            self.ram.wi32(s4 + 0x280, v);
            if v >= 0x14 {
                s5 |= 0x0100_0000;
            }
        }
        let mut s0 = a2.wrapping_mul(self.ram.ri32(s4 + 0x280)) / 128;
        let mut s3 = a2.wrapping_mul(self.ram.ri32(s4 + 0x288)) / 128;
        if s5 & 0x40 != 0 {
            s1 |= 0x0010_0000;
        } else if s5 & 0x100 != 0 {
            s1 |= 0x0040_0000;
        } else if s5 & 0x80 != 0 {
            s1 |= 0x0020_0000;
        }
        let mut fp: u32 = 0;
        let mut s6: u32 = 0;
        let r = |m: &Machine, a: u32| m.ram.r32(a);
        if s5 & 0x4000 == 0 && r(self, s2 + 0x12c) & 1 != 0 {
            let v1 = r(self, s2 + 0x12c);
            // the victim's guard against the attack's height
            let low_or_mid = |m: &Machine, s6: &mut u32| {
                let v1 = r(m, s2 + 0x128);
                if v1 & 0x20 == 0 && v1 & 1 != 0 {
                    *s6 = 0x4200_0000;
                }
            };
            if s5 & 0x40 != 0 {
                if v1 & 0x80 != 0 {
                    s6 = if v1 & 0x4000_0000 != 0 { 0 } else { 0x4200_0000 };
                } else if r(self, s2 + 0x128) & 0x10 != 0 {
                    s6 = 0x4200_0000;
                } else {
                    let v1 = r(self, s2 + 0x128);
                    if v1 & 0x20 == 0 && v1 & 1 != 0 && s5 & 0x80 != 0 {
                        s6 = 0x4200_0000;
                    }
                }
            } else if s5 & 0x80 != 0 || s5 & 0x100 != 0 {
                let v1 = r(self, s2 + 0x12c);
                if v1 & 0x80 != 0 {
                    if v1 & 0x4000_0000 == 0 {
                        s6 = 0x4200_0000;
                    }
                } else {
                    low_or_mid(self, &mut s6);
                }
            }
            if r(self, s2 + 0x12c) & 2 != 0 && s6 & 0x0200_0000 != 0 {
                s6 |= 4;
            }
        }
        if s5 & 0x0002_0000 != 0 && s6 & 4 == 0 {
            if s6 & 0x0200_0000 == 0 {
                s1 |= 0x0080_0400;
            } else {
                s1 |= 0x0100_0000;
                s0 /= 2;
            }
            s6 &= 0xbdff_ffff;
        }
        let f1d8 = |s3: i32| (s3.wrapping_mul(0x60).wrapping_add(0x800)) as f32 * f32::from_bits(0x3800_0000) * 100.0;
        if s6 != 0 {
            // a guarded hit
            let v = (r(self, s4 + 0x194).wrapping_add(r(self, s4 + 0x1a0))) as u16 as i16 as i32;
            self.ram.wi32(s2 + 0x1d4, v);
            if r(self, s4 + 0x284) == 0 {
                self.ram.w32(s4 + 0x284, 0x4000);
            }
            if r(self, s2 + 0x12c) & 0x4000_0000 != 0 {
                if self.ram.ri16(s4 + 0x14c) < 0xff {
                    let v = self.ram.r16(s4 + 0x14c).wrapping_add(1);
                    self.ram.w16(s4 + 0x14c, v);
                }
            } else {
                self.ram.w16(s4 + 0x14c, 1);
            }
            self.ram.wf32(s2 + 0x1d8, f1d8(s3));
            if s5 & 0x0002_0000 != 0 {
                self.f_142bbc((s3.wrapping_mul(3) / 2) as u32, 4);
            }
            if self.ram.r16(s4 + 0x12) & 0xf0 != 0 {
                self.ram.wi32(s2 + 0x258, s0.wrapping_neg() / 10);
            }
            let v = if s6 & 4 != 0 {
                let v1 = s3.wrapping_mul(3) / 4 + 6;
                self.ram.wi32(s2 + 0x294, v1);
                if self.ram.ri16(s2 + 0xa) == 0 {
                    let pad = self.ram.ri16(s2 + 4) as i32 as u32;
                    self.f_11f550(pad, 0, (v1 / 2) as u32, 1, s7);
                }
                let v = self.ram.ri32(s2 + 0x294);
                if v < 0xd {
                    self.ram.wi32(s2 + 0x294, 0xd);
                } else if v >= 0x79 {
                    self.ram.wi32(s2 + 0x294, 0x78);
                }
                self.ram.ri32(s2 + 0x294) - 0xc
            } else {
                let v1 = s3 / 2 + 5;
                self.ram.wi32(s2 + 0x294, v1);
                if self.ram.ri16(s2 + 0xa) == 0 {
                    let pad = self.ram.ri16(s2 + 4) as i32 as u32;
                    self.f_11f550(pad, 0, (v1 / 2) as u32, 1, s7);
                }
                let v = self.ram.ri32(s2 + 0x294);
                if v < 0xa {
                    self.ram.wi32(s2 + 0x294, 0xa);
                } else if v >= 0x19 {
                    self.ram.wi32(s2 + 0x294, 0x18);
                }
                self.ram.ri32(s2 + 0x294) - 2
            };
            self.ram.wi32(s2 + 0x294, v);
            self.ram.w32(s2 + 0x2a0, 0);
            let g = (self.ram.ri32(s4 + 0x280) / 8).wrapping_mul(0x3c);
            let v = if self.ram.r16(s2 + 0x12) & 0xf0 == 0 { g.wrapping_add(self.ram.ri32(s2 + 0x268)) } else { self.ram.ri32(s2 + 0x268).wrapping_sub(g) };
            self.ram.wi32(s2 + 0x268, v);
            if r(self, s2 + 0x128) & 0x800 != 0 {
                self.ram.w32(s2 + 0x1c4, 0x3f2f_0000);
                let f1 = self.ram.rf32(0x0020_bfac) / self.ram.ri32(s2 + 0x81c) as f32;
                self.ram.wf32(s2 + 0x1c0, f1);
                if self.ram.r16(s4 + 0x12) & 0xf0 != 0 {
                    self.ram.wf32(s2 + 0x1c0, f1 * 3.0 * 0.5);
                }
            }
            s1 &= 0xffff_fcbf;
            if s3 >= 0x1a {
                s1 |= 0x200;
            } else if s3 < 0x15 {
                s1 |= 0x40;
            } else {
                s1 |= 0x100;
            }
            if s1 & 0x0080_0000 != 0 {
                self.f_147b24(s2, s7);
            } else {
                let (d, h) = (r(self, s2 + 0x1d4), r(self, s4 + 0x284));
                self.f_147a24(s2, s7, d, h);
            }
            fp |= 0x20;
        } else {
            // a clean hit
            if r(self, s2 + 0x12c) & 0x2000_0000 != 0 {
                if self.ram.ri16(s4 + 0x14c) < 0xff {
                    let v = self.ram.r16(s4 + 0x14c).wrapping_add(1);
                    self.ram.w16(s4 + 0x14c, v);
                }
            } else {
                self.ram.w16(s4 + 0x14c, 1);
            }
            // the damage and stun scaled by the combo count
            match self.ram.ri16(s4 + 0x14c) as i32 as u32 {
                0 | 1 => {}
                2 => {
                    s3 = s3.wrapping_mul(9) / 10;
                    s0 = s0.wrapping_mul(9) / 10;
                }
                3 => {
                    s3 = s3.wrapping_shl(3) / 10;
                    s0 = s0.wrapping_shl(3) / 10;
                }
                4 => {
                    s3 = s3.wrapping_mul(7) / 10;
                    s0 = s0.wrapping_mul(7) / 10;
                }
                5 => {
                    s3 = s3.wrapping_mul(6) / 10;
                    s0 = s0.wrapping_mul(6) / 10;
                }
                6 => {
                    s3 /= 2;
                    s0 /= 2;
                }
                7 => {
                    s3 = s3.wrapping_shl(2) / 10;
                    s0 = s0.wrapping_shl(2) / 10;
                }
                8 => {
                    s3 = s3.wrapping_mul(3) / 10;
                    s0 = s0.wrapping_mul(3) / 10;
                }
                9 => {
                    s3 /= 5;
                    s0 /= 5;
                }
                _ => {
                    s3 /= 10;
                    s0 /= 10;
                }
            }
            s6 = 0x2400_0000;
            self.ram.wf32(s2 + 0x1d8, f1d8(s3));
            s0 = s0.wrapping_mul(self.ram.ri32(s4 + 0x824)) / 256;
            let prod = s0.wrapping_mul(self.ram.ri32(s2 + 0x828));
            let a0v = if prod < 0 { prod.wrapping_add(0xff) } else { prod };
            s0 = a0v >> 8;
            if self.ram.r64(s2 + 0x128) & 0x2000_0000_0000_0100 == 0x2000_0000_0000_0100 {
                s0 = s0.wrapping_add(((a0v as u32) >> 31) as i32) >> 1;
            } else {
                let v1 = r(self, s2 + 0x128);
                if v1 & 0x800 == 0 && v1 & 0x0803_0000 != 0 && r(self, s4 + 0x134) & 0x1000 == 0 {
                    s0 = s0.wrapping_mul(3) / 4;
                }
            }
            if s3 <= 2 {
                s3 = 3;
            }
            if s0 <= 2 {
                s0 = 3;
            }
            self.f_142bbc((s3.wrapping_mul(3) / 4) as u32, 4);
            self.ram.wi32(s2 + 0x258, s0);
            s1 &= 0xffff_fcbf;
            let v = s3 + 6;
            self.ram.wi32(s2 + 0x29c, v);
            if v < 0x10 {
                self.ram.wi32(s2 + 0x29c, 0x10);
            }
            let v1 = self.ram.ri32(s2 + 0x29c);
            self.ram.wi32(s2 + 0x2a0, (v1 - 5) << 8);
            let v = if v1 >= 0x1b {
                s1 |= 0x200;
                v1 - 0x1a
            } else {
                let v1 = self.ram.ri32(s2 + 0x29c);
                if v1 < 0x16 {
                    s1 |= 0x40;
                    self.ram.ri32(s2 + 0x29c) - 0x10
                } else {
                    s1 |= 0x100;
                    v1 - 0x15
                }
            };
            self.ram.wi32(s2 + 0x29c, v);
            // the reaction by the attack's kind and the victim's state
            let v1 = r(self, s2 + 0x128);
            let mut add: Option<u32> = None;
            if v1 & 0x800 == 0 && v1 & 0x0803_0000 != 0 {
                add = Some(0x0200_0400);
            } else if self.ram.r64(s2 + 0x128) & 0x0004_0000_0000_0800 != 0 {
                s1 &= 0xfeff_ffff;
                add = Some(if s5 & 0x0008_0000 != 0 {
                    if r(self, s2 + 0x128) & 0x80 != 0 {
                        0x0080_4400
                    } else {
                        0x0080_0c00
                    }
                } else if s5 & 0x0400_0000 != 0 {
                    0x0084_0400
                } else if s5 & 0x0100_0000 != 0 {
                    0x0081_0400
                } else if s5 & 0x0020_0000 != 0 {
                    0x0080_2400
                } else {
                    0x0080_4400
                });
            } else if r(self, s2 + 0x128) & 0x100 != 0 {
                self.ram.w32(s2 + 0x1c0, 0);
                self.ram.w32(s2 + 0x1c4, 0);
                add = if s5 & 0x0008_0000 != 0 {
                    Some(0x0080_0c00)
                } else if s5 & 0x0040_0000 != 0 {
                    Some(0x0080_4400)
                } else if s5 & 0x0020_0000 != 0 {
                    Some(0x0080_2400)
                } else if s5 & 0x0100_0000 != 0 {
                    Some(0x0081_0400)
                } else if s5 & 0x0400_0000 != 0 {
                    Some(0x0084_0400)
                } else if s5 & 0x0010_0000 != 0 {
                    Some(0x0080_4400)
                } else {
                    None
                };
            } else {
                self.ram.w32(s2 + 0x1c0, 0);
                self.ram.w32(s2 + 0x1c4, 0);
                let held = s5 & 0x0001_0000 != 0;
                let air = s1 & 0x0800_0000 != 0;
                if s5 & 0x0008_0000 != 0 {
                    if held {
                        if air {
                            if s1 & 0x0080_0000 != 0 {
                                s1 |= 0xc00;
                            } else {
                                add = Some(0x0080_4400);
                            }
                        }
                    } else if air || s1 & 0x0080_0000 != 0 {
                        s1 |= 0xc00;
                    } else {
                        add = Some(0x0080_4400);
                    }
                } else if s5 & 0x0040_0000 != 0 {
                    if held {
                        if air {
                            s1 |= 0x4400;
                        }
                    } else if air {
                        if s1 & 0x0080_0000 != 0 {
                            s1 |= 0xc00;
                        } else {
                            add = Some(0x0080_4400);
                        }
                    } else {
                        s1 |= 0x4400;
                    }
                } else if s5 & 0x0020_0000 != 0 {
                    if held {
                        if air {
                            s1 |= 0x2400;
                        }
                    } else if air {
                        add = Some(0x0080_2400);
                    } else {
                        s1 |= 0x2400;
                    }
                } else if s5 & 0x0100_0000 != 0 {
                    if held {
                        if air {
                            add = Some(0x0001_0400);
                        }
                    } else {
                        add = Some(if air { 0x0081_0400 } else { 0x0001_0400 });
                    }
                } else if s5 & 0x0400_0000 != 0 {
                    if held {
                        if air {
                            add = Some(0x0004_0400);
                        }
                    } else {
                        add = Some(if air { 0x0084_0400 } else { 0x0004_0400 });
                    }
                } else if s5 & 0x0010_0000 != 0 {
                    if !held || air {
                        s1 |= 0x1400;
                    }
                } else if s5 & 0x0080_0000 != 0 {
                    if !held || air {
                        s1 |= 0x8400;
                    }
                } else if s5 & 0x1000 != 0 && r(self, s2 + 0x128) & 0x0003_0000 != 0 && r(self, s2 + 0x12c) & 0x80 == 0 {
                    add = Some(0x0200_0400);
                }
            }
            if let Some(v) = add {
                s1 |= v;
            }
            if s1 & 0x0100_0000 != 0 {
                s1 &= 0xff7a_93ff;
            }
            let v = (r(self, s4 + 0x194).wrapping_add(r(self, s4 + 0x1a0))) as u16 as i16 as i32;
            self.ram.wi32(s2 + 0x1d4, v);
            if s1 & 0x0080_0400 == 0x0080_0400 {
                if r(self, s4 + 0x284) == 0 {
                    self.ram.w32(s4 + 0x284, 0x4000);
                } else {
                    let v = (r(self, s4 + 0x194).wrapping_add(r(self, s4 + 0x27c))) as u16 as i16 as i32;
                    self.ram.wi32(s2 + 0x1d4, v);
                }
            }
            let v1 = self.ram.ri32(s2 + 0x298);
            if v1 >= 0 {
                if s1 & 0x0200_0000 != 0 {
                    self.ram.wi32(s2 + 0x298, v1 / 2);
                } else {
                    let v = (s3 << 8).wrapping_add(self.ram.ri32(s2 + 0x298));
                    self.ram.wi32(s2 + 0x298, v);
                    if v > 0x12c00 {
                        self.ram.wi32(s2 + 0x298, 0x12c00);
                    }
                }
            }
            if self.ram.r16(s4 + 0x12) & 0xf0 == 0 && r(self, s4 + 0x13c) & 0x8000 == 0 {
                let v = (self.ram.ri32(s4 + 0x280) / 2).wrapping_mul(0x3c).wrapping_add(self.ram.ri32(s4 + 0x268));
                self.ram.wi32(s4 + 0x268, v);
            }
            let d = self.ram.ri32(s2 + 0x258);
            let v = if self.ram.r16(s2 + 0x12) & 0xf0 == 0 { (d / 3).wrapping_mul(0x3c).wrapping_add(self.ram.ri32(s2 + 0x268)) } else { self.ram.ri32(s2 + 0x268).wrapping_sub(d.wrapping_mul(0x78)) };
            self.ram.wi32(s2 + 0x268, v);
            let (d, h) = (r(self, s2 + 0x1d4), r(self, s4 + 0x284));
            if s1 & 0x0100_0000 != 0 {
                self.f_1476e0(s2, s7, d, h);
            } else {
                self.f_1477f4(s2, s7, d, h, s3 as u32);
            }
            fp |= 8;
        }
        // the knock-back
        if self.ram.rf32(s2 + 0x1d8) != 0.0 {
            self.ram.w32(s2 + 0x1dc, 0x3f50_0000);
        }
        if s1 & 0x800 != 0 || s1 & 0x0080_4000 == 0x0080_4000 {
            self.f_139a78(s4, s2);
        } else if s1 & 0x0081_0000 == 0x0081_0000 {
            self.f_139c28(s4, s2);
        } else if s1 & 0x0080_2000 == 0x0080_2000 {
            self.f_139d20(s4, s2);
        } else if s1 & 0x0084_0000 == 0x0084_0000 {
            self.f_139e98(s4, s2);
        }
        if r(self, s2 + 0x124) & 4 != 0 {
            let v = self.ram.rf32(s2 + 0x1d8) * 0.5;
            self.ram.wf32(s2 + 0x1d8, v);
            let v = self.ram.rf32(s2 + 0x1cc) * 0.5;
            self.ram.wf32(s2 + 0x1cc, v);
        }
        let f1 = self.ram.rf32(s2 + 0x1d8);
        if f1 != 0.0 {
            if f1 < 0.0 {
                self.ram.wf32(s2 + 0x1d8, 0.0);
            }
            let f12 = self.ram.rf32(s2 + 0x1d8) * 500.0 / self.ram.ri32(s2 + 0x81c) as f32;
            self.ram.wf32(s2 + 0x1d8, f12);
            if f12 as f64 > dconst(self, 0x001f_ec98) {
                self.ram.w32(s2 + 0x1d8, 0x4296_0000);
            }
        }
        if s5 & 0x2000_0000 != 0 && s6 & 0x0400_0000 != 0 {
            s1 |= 0x0008_0000;
            self.ram.w32(s2 + 0x1d8, 0);
        }
        let v1 = self.ram.ri32(s4 + 0x284);
        if v1 < -0xb6 && v1 >= -0x7f48 && s6 & 0x0400_0000 != 0 {
            let v = -self.ram.rf32(s2 + 0x1cc);
            self.ram.wf32(s2 + 0x1cc, v);
        }
        self.ram.w32(s2 + 0x138, s1);
        let v = (r(self, s2 + 0x12c) & 0xf9ff_ffff) | s6;
        self.ram.w32(s2 + 0x12c, v);
        let v = fp | r(self, s4 + 0x12c);
        self.ram.w32(s4 + 0x12c, v);
    }
}
