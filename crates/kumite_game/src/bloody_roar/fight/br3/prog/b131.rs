//! The PS2 game's code at 0x131000..0x135000, ported (engine addition): see `prog` for the conventions. The
//! fighter's core state: its per-frame counters and timers, the move number it asked for, its form (human / beast)
//! and model, its debug frame-data display, and the choice of the next move from its flags.
//!
//! Fighter fields named by offset (the fighter block `f`): +0x4 player (i16), +0x12 form word (low nibble the beast
//! bit, 0xf0 the form slot), +0x24 the opponent, +0x110 the model object, +0x114 the motion, +0x128..+0x140 flag
//! words, +0x21c the time rate (0x100 = 1), +0x220 the move asked for, +0x224 the move playing.
//!
//! State: none (the game's memory). The one function that hands stack memory to a callee (0x1312ec) uses a fixed
//! frame of its own above the heap (`FRAME_1312EC`).

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::collapsible_match, clippy::if_same_then_else, clippy::needless_return)]

use super::super::Machine;

/// The game's small-data words this file uses (gp = 0x213ef0).
const GP_5F90: u32 = 0x0020_df60; // gp - 0x5f90: input bits (0xc0 held)
const GP_5F98: u32 = 0x0020_df58; // gp - 0x5f98: input bits (0x1000 0x2000 0x4000 0x8000 directions)
const GP_5F9C: u32 = 0x0020_df54; // gp - 0x5f9c: scratch move number
const GP_5FA0: u32 = 0x0020_df50; // gp - 0x5fa0: the move chosen (the last result)
const GP_72DC: u32 = 0x0020_cc14; // gp - 0x72dc: a counter cleared each frame
const GP_6900: u32 = 0x0020_d5f0; // gp - 0x6900: the game mode word
const GP_7F54: u32 = 0x0020_bf9c; // gp - 0x7f54: a small float (1e-4)

/// The debug frame-data display's tables (0x1328e4): per player a button-press counter (u16, gp - 0x5fb8), a state
/// (i16, gp - 0x5fb0), the rows used (i16, gp - 0x5fa8) and frames counted (u16, gp - 0x5fa6) (4 bytes per player),
/// the rows (11 x 12 bytes per player) and each row's flag word (11 x 8 bytes per player).
const FD_PRESS: u32 = 0x0020_df38;
const FD_STATE: u32 = 0x0020_df40;
const FD_COUNT: u32 = 0x0020_df48;
const FD_FRAMES: u32 = 0x0020_df4a;
const FD_ROWS: u32 = 0x0020_ea40;
const FD_FLAGS: u32 = 0x0020_eb48;

/// The stack frame of 0x1312ec (0x20 bytes: a copy of a vector at +0, two floats the callee writes at +0x10, +0x14),
/// placed above the heap (the program has it on its stack).
const FRAME_1312EC: u32 = 0x01ef_b100;

impl Machine {
    /// 0x1310d8: the fighter's state words cleared for a new round: the flag words, the move numbers (-1), the
    /// counters and timers, +0x2a4 = 0x1e00, +0x15c the floor height (0x145984), the rates at +0x81c..+0x828.
    pub(crate) fn f_1310d8(&mut self, a0: u32) {
        let f = a0;
        for o in [0x128, 0x12c, 0x130, 0x134, 0x138, 0x13c, 0x140] {
            self.ram.w32(f + o, 0);
        }
        self.ram.w32(f + 0x21c, 0x100);
        for o in [0x220, 0x224, 0x228, 0x230, 0x234, 0x238] {
            self.ram.w32(f + o, 0xffff_ffff);
        }
        self.ram.w32(f + 0x23c, 0);
        let mut o = 0x26c;
        while o <= 0x2a0 {
            self.ram.w32(f + o, 0);
            o += 4;
        }
        self.ram.w32(f + 0x2a4, 0x1e00);
        for o in [0x2a8, 0x2ac, 0x2b0, 0x2b4, 0x2b8] {
            self.ram.w32(f + o, 0);
        }
        let y = self.f_145984();
        self.ram.wf32(f + 0x15c, y);
        self.ram.w32(f + 0x81c, 0x208);
        self.ram.w32(f + 0x820, 0x100);
        self.ram.w32(f + 0x824, 0x100);
        self.ram.w32(f + 0x828, 0x100);
    }

    /// 0x1311b8: the fighter's short timers counted down (+0x506, +0x7ee, +0x7de: at 0 their move numbers are
    /// cleared), the queued move pair reset, and the +0x370 input bits (0x88 == 8) raising flag 0x40000 of +0x130.
    pub(crate) fn f_1311b8(&mut self, a0: u32) {
        let f = a0;
        if self.ram.ri16(f + 0x506) != 0 {
            let n = self.ram.r16(f + 0x506).wrapping_sub(1);
            self.ram.w16(f + 0x506, n);
            if n == 0 {
                self.ram.w16(f + 0x504, 0xffff);
            }
        }
        if self.ram.ri16(f + 0x7ee) != 0 {
            let n = self.ram.r16(f + 0x7ee).wrapping_sub(1);
            self.ram.w16(f + 0x7ee, n);
            if n == 0 {
                self.ram.w16(f + 0x7ec, 0xffff);
            }
        }
        if self.ram.ri16(f + 0x7de) != 0 {
            if self.ram.r32(f + 0x7d8) & 0x8000 == 0 {
                let n = self.ram.r16(f + 0x7de).wrapping_sub(1);
                self.ram.w16(f + 0x7de, n);
                if n == 0 {
                    self.ram.w16(f + 0x7dc, 0xffff);
                    self.ram.w16(f + 0x7e4, 0xffff);
                }
            }
        }
        if self.ram.ri32(f + 0x128) >= 0 {
            if self.ram.ri16(f + 0x7d2) != self.ram.ri16(f + 0x7d4) {
                self.ram.w16(f + 0x7d4, 0);
                self.ram.w16(f + 0x7d2, 0);
                self.ram.w16(f + 0x7d6, 0xffff);
            }
        }
        if self.ram.r32(f + 0x370) & 0x88 == 8 {
            let v = self.ram.r32(f + 0x130) | 0x40000;
            self.ram.w32(f + 0x130, v);
            self.f_138928(f + 0x508);
            let v = self.ram.r32(f + 0x13c) & 0xfdff_ffff;
            self.ram.w32(f + 0x13c, v);
        } else if self.ram.ri32(f + 0x128) >= 0 {
            let v = self.ram.r32(f + 0x130) & 0xfffb_ffff;
            self.ram.w32(f + 0x130, v);
        }
    }

    /// 0x1312ec: the fighter's ground contact: the floor under its motion slot 3 and 100 units below its position
    /// (0x145998 twice); when both hit, it is landed (+0x12c bit 31, +0x15c the floor height, the move numbers
    /// cleared, +0x130 bit 0x20000000).
    pub(crate) fn f_1312ec(&mut self, a0: u32) {
        let f = a0;
        let sp = FRAME_1312EC;
        let y = self.f_145984();
        self.ram.wf32(f + 0x15c, y);
        let w = self.ram.r32(f + 0x12c);
        let was = w & 0x8000_0000;
        self.ram.w32(f + 0x12c, w & 0x7fff_ffff);
        let obj = self.ram.r32(f + 0x110);
        let i = self.f_16e40c(obj, 3);
        let obj = self.ram.r32(f + 0x110);
        let at = (i << 6).wrapping_add(self.ram.r32(obj + 0x1c)).wrapping_add(0x30);
        if self.f_145998(at, sp + 0x10) == 0 {
            return;
        }
        self.ram.copy(sp, f + 0x180, 16);
        let y = (self.ram.rf32(sp + 4) as f64 - 100.0) as f32;
        self.ram.wf32(sp + 4, y);
        if self.f_145998(sp, sp + 0x14) == 0 {
            return;
        }
        if was == 0 {
            let v = self.ram.r32(f + 0x12c) & 0xfeff_ffff;
            self.ram.w32(f + 0x12c, v);
            let v = self.ram.r32(f + 0x13c) & 0xffff_fff8;
            self.ram.w32(f + 0x13c, v);
        }
        let v = self.ram.r32(f + 0x12c) | 0x8000_0000;
        self.ram.w32(f + 0x12c, v);
        let w0 = self.ram.r32(f);
        if w0 & 0x10 != 0 {
            self.ram.w32(f + 0x298, 0xffff_ffff);
            self.ram.w32(f, w0 | 0x20);
        }
        self.ram.w32(f + 0x244, 0xffff_ffff);
        self.ram.w32(f + 0x248, 0xffff_ffff);
        self.ram.w32(f + 0x240, 0xffff_ffff);
        let v = self.ram.r32(f + 0x12c) | 0x80000;
        self.ram.w32(f + 0x12c, v);
        let h = self.ram.r32(sp + 0x10);
        self.ram.w32(f + 0x15c, h);
        let v = self.ram.r32(f + 0x130) | 0x2000_0000;
        self.ram.w32(f + 0x130, v);
    }

    /// 0x131450: the fighter's +0x12c flags taken from the opponent's state (+0x128): 0x1000 when the opponent is
    /// in the air (bit 31), 0xa00 for its 0x30000 states (not 0x40800), 0x200 when 0x8000000 without 0x40000.
    pub(crate) fn f_131450(&mut self, a0: u32) {
        let f = a0;
        let v = self.ram.r32(f + 0x13c) & 0xffff_f7ff;
        self.ram.w32(f + 0x13c, v);
        let w = self.ram.r32(f + 0x12c) & 0xefff_a5fc;
        self.ram.w32(f + 0x12c, w);
        let opp = self.ram.r32(f + 0x24);
        if self.ram.ri32(opp + 0x128) < 0 {
            self.ram.w32(f + 0x12c, w | 0x1000);
        }
        let opp = self.ram.r32(f + 0x24);
        let s = self.ram.r32(opp + 0x128);
        if s & 0x30000 != 0 && s & 0x40800 == 0 {
            let v = self.ram.r32(f + 0x12c) | 0xa00;
            self.ram.w32(f + 0x12c, v);
        }
        let opp = self.ram.r32(f + 0x24);
        if self.ram.r32(opp + 0x128) & 0x0804_0000 == 0x0800_0000 {
            let v = self.ram.r32(f + 0x12c) | 0x200;
            self.ram.w32(f + 0x12c, v);
        }
    }

    /// 0x1314f4: the fighter's next move asked for (0x1364fc), and the throw check (0x13e170 / 0x13e1c4) when
    /// nothing counted; a new move number goes to +0x220, its bit 0x8000 to +0x12c flag 0x40.
    pub(crate) fn f_1314f4(&mut self, a0: u32) {
        let f = a0;
        self.ram.w32(GP_72DC, 0);
        let m = self.f_1364fc(f);
        if self.ram.r32(GP_72DC) == 0 && self.f_13e170(f) != 0 {
            self.f_13e1c4(f);
        }
        if (m as i32) < 0 {
            return;
        }
        let n = m & 0x1fff;
        if self.ram.r32(f + 0x220) == n {
            return;
        }
        self.ram.w32(f + 0x220, n);
        let v = if m & 0x8000 == 0 { self.ram.r32(f + 0x12c) & 0xffff_ffbf } else { self.ram.r32(f + 0x12c) | 0x40 };
        self.ram.w32(f + 0x12c, v);
    }

    /// 0x131594: a new move started when the one asked for (+0x220, maybe the pending +0x22c) differs from the one
    /// playing (+0x224): its flags and counters reset. 1 when it did.
    pub(crate) fn f_131594(&mut self, a0: u32) -> u32 {
        let f = a0;
        let mut skip = false;
        if self.ram.r32(f + 0x818) & 8 != 0 {
            let slot = self.ram.ri16(f + 0x12) as i32 / 16;
            if slot != 3 {
                skip = true;
            }
        }
        if !skip {
            let w = self.ram.r32(f);
            if w & 0x800 != 0 {
                self.ram.w32(f, w & 0xffff_f7ff);
                let v = self.ram.r32(f + 0x22c);
                self.ram.w32(f + 0x220, v);
            }
            let w = self.ram.r32(f);
            if w & 0x1000 != 0 && self.ram.r32(f + 0x12c) & 0x1000_0000 != 0 {
                self.ram.w32(f, w & 0xffff_efff);
                let v = self.ram.r32(f + 0x22c);
                self.ram.w32(f + 0x220, v);
            }
        }
        if self.ram.ri32(f + 0x220) < 0 {
            return 0;
        }
        let m = self.ram.r32(f + 0x220);
        if m == self.ram.r32(f + 0x224) {
            return 0;
        }
        if (m as i32) >= 0x90 {
            let v = self.ram.r32(f + 0x12c) & 0xefff_bffc;
            self.ram.w32(f + 0x12c, v);
            self.ram.w32(f + 0x234, m.wrapping_sub(0x90));
        }
        let v = self.ram.r32(f + 0x12c) & 0xfffc_7fc7;
        self.ram.w32(f + 0x12c, v);
        let v = self.ram.r32(f + 0x130) & 0xa1df_ffae;
        self.ram.w32(f + 0x130, v);
        let v = self.ram.r32(f + 0x13c) & 0xffff_dfef;
        self.ram.w32(f + 0x13c, v);
        self.f_131714(f, 0, 0.0, 0.0);
        self.ram.w32(f + 0x1b8, 0);
        self.ram.w32(f + 0x1bc, 0);
        self.ram.w32(f + 0x144, 0xffff_ffff);
        self.ram.w32(f + 0x278, 0xffff_ffff);
        self.f_13bb94(f);
        self.ram.w32(f + 0x148, 0);
        self.ram.w32(f + 0x274, 0);
        self.ram.w32(f + 0x270, 0);
        self.ram.w32(f + 0x26c, 0);
        self.ram.w32(f + 0x23c, 0);
        self.ram.w32(f + 0x28c, 0);
        self.ram.w32(f + 0x290, 0xffff_ffff);
        1
    }

    /// 0x131714: the fighter's height glide (+0x118 start, +0x11c end, +0x120 rate) cleared.
    pub(crate) fn f_131714(&mut self, a0: u32, a1: u32, f12: f32, f13: f32) {
        let _ = (a1, f12, f13);
        self.ram.w32(a0 + 0x118, 0);
        self.ram.w32(a0 + 0x11c, 0);
        self.ram.w32(a0 + 0x120, 0);
    }

    /// 0x1317b8: message 0x14 (the player, a1, a2) put in the shared message block (0x1f54f4) and sent to the
    /// tasks at priority 0x100 (0x124d2c).
    pub(crate) fn f_1317b8(&mut self, a0: u32, a1: u32, a2: u32) {
        let base = 0x001f_5288 + 0x26c;
        let m = self.ram.r32(base);
        self.ram.w32(m + 0x34, 0x14);
        let m = self.ram.r32(base);
        let p = self.ram.ri16(a0 + 4) as i32 as u32;
        self.ram.w32(m + 0x38, p);
        let m = self.ram.r32(base);
        self.ram.w32(m + 0x3c, a1);
        let m = self.ram.r32(base);
        self.ram.w32(m + 0x40, a2);
        self.f_124d2c(0x100);
    }

    /// 0x131850: the fighter's +0x28c set to a1 frames (x 0x100).
    pub(crate) fn f_131850(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 0x28c, a1 << 8);
    }

    /// 0x13185c: the fighter's +0x290 set to a1 frames (x 0x100), -1 when a1 is negative.
    pub(crate) fn f_13185c(&mut self, a0: u32, a1: u32) {
        let v = if (a1 as i32) < 0 { 0xffff_ffff } else { a1 << 8 };
        self.ram.w32(a0 + 0x290, v);
    }

    /// 0x131878: the fighter's height glide set from its motion (+0x118 the motion's start, +0x11c its end, +0x120
    /// the rate over the opponent's +0x290 frames or the motion's length, plus a1 and the opponent's +0x28c).
    pub(crate) fn f_131878(&mut self, a0: u32, a1: u32) {
        let f = a0;
        let mot = self.ram.r32(f + 0x114);
        let opp = self.ram.r32(f + 0x24);
        let omot = self.ram.r32(opp + 0x114);
        if self.ram.ri32(opp + 0x290) < 0 {
            return;
        }
        let v = self.ram.r32(f + 0x12c) | 0x10;
        self.ram.w32(f + 0x12c, v);
        let mut n = self.ram.r32(opp + 0x290);
        if n == 0 {
            let end = self.ram.rf32(self.ram.r32(omot + 0x20) + 0xc);
            let a = self.f_179fc4(end);
            let start = self.ram.rf32(omot + 0x10);
            let b = self.f_179fc4(start);
            n = a.wrapping_sub(b).wrapping_add(1);
        }
        let opp = self.ram.r32(f + 0x24);
        let n = n.wrapping_add(a1.wrapping_add(self.ram.r32(opp + 0x28c)));
        let s = self.ram.rf32(mot + 0x10);
        self.ram.wf32(f + 0x118, s);
        let e = self.ram.rf32(self.ram.r32(mot + 0x20) + 0xc);
        self.ram.wf32(f + 0x11c, e);
        let q = n as i32 as f32 / 60.0;
        self.ram.wf32(f + 0x120, (e - s) / q);
    }

    /// 0x13196c: the fighter's time rate (+0x21c and its motion's +0x2c): a1, else +0x820 in its 0x80000000 state
    /// (not move 0xbe), else 0x100.
    pub(crate) fn f_13196c(&mut self, a0: u32, a1: u32) {
        let mut r = 0x100;
        if self.ram.r32(a0 + 0x128) & 0xc000_0000 == 0x8000_0000 && self.ram.r32(a0 + 0x220) != 0xbe {
            r = self.ram.r32(a0 + 0x820);
        }
        if a1 != 0 {
            r = a1;
        }
        self.ram.w32(a0 + 0x21c, r);
        let m = self.ram.r32(self.ram.r32(a0 + 0x1c) + 0x18);
        self.ram.w32(m + 0x2c, r);
    }

    /// 0x1319b4: the fighter's per-frame timers: its motion speed from the time rate (and the height glide), the
    /// move's frame count, the end / time / delay timers (+0x274 +0x270 +0x278), the hold timers +0x2a8 +0x2ac, and
    /// the two voice timers (+0x814 / +0x808: the sound at +0x810 / +0x804 played when they run out).
    pub(crate) fn f_1319b4(&mut self, a0: u32) {
        let f = a0;
        let mot = self.ram.r32(f + 0x114);
        let k = f64::from_bits(self.ram.r64(0x001f_e870));
        let speed = (self.ram.ri32(f + 0x21c) as f32 as f64 * k * (1.0 / 256.0)) as f32;
        self.ram.wf32(mot + 0x14, speed);
        let rate = self.ram.rf32(f + 0x120);
        if rate != 0.0 {
            let m = self.ram.r32(f + 0x114);
            let lo = self.ram.rf32(f + 0x118) - self.ram.rf32(GP_7F54);
            let y = self.ram.rf32(m + 0x10);
            if lo <= y && y <= self.ram.rf32(f + 0x11c) {
                let v = self.ram.rf32(m + 0x14) * rate;
                self.ram.wf32(m + 0x14, v);
            }
        }
        let t = self.ram.r32(f + 0x21c);
        let v = self.ram.r32(f + 0x23c).wrapping_add(t);
        self.ram.w32(f + 0x23c, v);
        let v = self.ram.r32(f + 0x26c).wrapping_add(t);
        self.ram.w32(f + 0x26c, v);
        let end = self.ram.ri32(f + 0x274);
        if end > 0 {
            let v = end.wrapping_sub(t as i32);
            self.ram.wi32(f + 0x274, v);
            if v < t as i32 {
                self.ram.w32(f + 0x274, 0);
                let opp = self.ram.r32(f + 0x24);
                if self.ram.r32(opp + 0x128) & 0x1000_0200 != 0x1000_0200 || self.ram.r32(opp + 0x13c) & 0x20 == 0 {
                    self.ram.w32(f + 0x144, 0);
                }
                let v = self.ram.r32(f + 0x13c) | 0x800;
                self.ram.w32(f + 0x13c, v);
            }
        }
        let time = self.ram.ri32(f + 0x270);
        if time > 0 {
            let v = time.wrapping_sub(self.ram.ri32(f + 0x21c));
            self.ram.wi32(f + 0x270, v);
            if v <= 0 {
                self.ram.w32(f + 0x270, 0);
                self.ram.w32(f + 0x144, 0xffff_ffff);
            }
        }
        // the doubleword at +0x270 (the time and end timers both 0)
        if self.ram.r64(f + 0x270) == 0 {
            let d = self.ram.ri32(f + 0x278);
            if d >= 0 {
                let v = d.wrapping_add(self.ram.ri32(f + 0x21c));
                self.ram.wi32(f + 0x278, v);
            }
        }
        let g = self.ram.ri32(f + 0x2a8);
        if g > 0 {
            self.ram.w32(f + 0x148, 0xffff_ffff);
            let v = g.wrapping_sub(self.ram.ri32(f + 0x21c));
            self.ram.wi32(f + 0x2a8, v);
            if v <= 0 || self.ram.r32(f + 0x220) != 1 {
                self.ram.w32(f + 0x2a8, 0);
                self.ram.w32(f + 0x148, 0);
            }
        }
        let opp = self.ram.r32(f + 0x24);
        if self.ram.r32(opp + 0x128) & 0x1000_0200 == 0x1000_0200 && self.ram.r32(opp + 0x2b8) == 0 {
            if self.ram.ri32(f + 0x144) >= 0 {
                self.ram.w32(f + 0x144, 0xffff_ffff);
            }
        }
        let w = self.ram.r32(f + 0x13c);
        let set = self.ram.ri32(f + 0x134) < 0 && self.ram.ri32(f + 0x270) < 0xc00 && self.ram.ri32(f + 0x21c) >= self.ram.ri32(f + 0x278);
        let w = if set { w | 0x4000 } else { w & 0xffff_bfff };
        self.ram.w32(f + 0x13c, w);
        let lev = self.ram.ri32(f + 0x2ac);
        if lev > 0 {
            if self.ram.r16(f + 0x370) & 0xf0e8 != 0 {
                let v = lev.wrapping_sub(self.ram.ri32(f + 0x21c) << 1);
                self.ram.wi32(f + 0x2ac, v);
            }
            let v = self.ram.ri32(f + 0x2ac).wrapping_sub(self.ram.ri32(f + 0x21c));
            self.ram.wi32(f + 0x2ac, v);
            if v <= 0 {
                self.ram.w32(f + 0x2ac, 0);
            }
            self.f_13ea54(f);
            self.f_13ea7c(f, 0);
        }
        let t1 = self.ram.ri32(f + 0x814);
        if t1 > 0 {
            let v = t1.wrapping_sub(self.ram.ri32(f + 0x21c));
            self.ram.wi32(f + 0x814, v);
            if v <= 0 {
                self.ram.w32(f + 0x814, 0);
                let s = self.ram.r32(f + 0x810);
                if (s as i32) >= 0 && self.ram.ri32(f + 0x128) < 0 {
                    if s & 0xf00 == 0x200 {
                        let n = ((self.ram.ri16(f + 4) as i32) << 8) as u32;
                        self.f_1c5128(0x300, n.wrapping_add(s));
                    } else {
                        let s = self.ram.r32(f + 0x810);
                        self.f_1c5128(0x300, s);
                    }
                }
            }
        }
        let t2 = self.ram.ri32(f + 0x808);
        if t2 > 0 {
            let v = t2.wrapping_sub(self.ram.ri32(f + 0x21c));
            self.ram.wi32(f + 0x808, v);
            if v <= 0 {
                self.ram.w32(f + 0x808, 0);
                let s = self.ram.r32(f + 0x804);
                if (s as i32) >= 0 {
                    if s & 0xf00 == 0x200 {
                        let n = ((self.ram.ri16(f + 4) as i32) << 8) as u32;
                        self.f_1c5128(0x300, n.wrapping_add(s));
                    } else {
                        let s = self.ram.r32(f + 0x804);
                        self.f_1c5128(0x300, s);
                    }
                }
            }
        }
    }

    /// 0x131d34: a hit's power (+0x280) and damage (+0x288) set (a1 0), added to (1, 2) or scaled by the guard
    /// rate +0x264 (3); +0x790 adds the power; the opponent's hit sound class (+0x80c) and this fighter's impact
    /// sound (+0x810) from the hit's kind (+0x134 0x38) and power.
    pub(crate) fn f_131d34(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let f = a0;
        let mode = a1 as i32;
        let mut p = a2;
        if mode < 3 {
            if mode > 0 {
                let v = p.wrapping_add(self.ram.r32(f + 0x280));
                self.ram.w32(f + 0x280, v);
                let v = a3.wrapping_add(self.ram.r32(f + 0x288));
                self.ram.w32(f + 0x288, v);
            } else if mode == 0 {
                self.ram.w32(f + 0x280, p);
                self.ram.w32(f + 0x288, a3);
            }
        } else if mode == 3 {
            let k = if self.ram.r32(f + 0x13c) & 0x100 != 0 { (self.ram.ri32(f + 0x264) << 1).wrapping_add(0x12bfb) } else { (self.ram.ri32(f + 0x264) << 2).wrapping_add(0x1a3f9) };
            p = ((p as i32).wrapping_mul(k) / 0x257f6) as u32;
            self.ram.w32(f + 0x280, p);
            self.ram.w32(f + 0x288, a3);
        }
        let v = self.ram.r16(f + 0x790).wrapping_add(p as u16);
        self.ram.w16(f + 0x790, v);
        let c = if self.ram.r32(f + 0x134) & 0x1000_0000 != 0 { 0x10b } else { 0x100 };
        let opp = self.ram.r32(f + 0x24);
        self.ram.w32(opp + 0x80c, c);
        let kind = self.ram.r32(f + 0x134) & 0x38;
        let s = match kind {
            8 => 0x110,
            0 | 0x20 => 0x112,
            0x10 => 0x111,
            _ => {
                if self.ram.ri32(f + 0x280) >= 0x1a {
                    0x112
                } else if self.ram.ri32(f + 0x280) >= 0x15 {
                    0x111
                } else {
                    0x110
                }
            }
        };
        self.ram.w32(f + 0x810, s);
    }

    /// 0x131e88: the hit's angle (+0x284 = a1) and direction (+0x27c = a2 as i16, negated when the motion is
    /// mirrored).
    pub(crate) fn f_131e88(&mut self, a0: u32, a1: u32, a2: u32) {
        self.ram.w32(a0 + 0x284, a1);
        let mot = self.ram.r32(a0 + 0x114);
        let v = if self.ram.r32(mot) & 4 != 0 { a2.wrapping_neg() } else { a2 };
        self.ram.wi32(a0 + 0x27c, v as u16 as i16 as i32);
    }

    /// 0x131eb8: the move's timers set: delay +0x278 (0 or -1 from a1), end +0x274 (a2 frames, -1 ends it now with
    /// 0x147b80), time +0x270 (a3 frames or -1); +0x814 the end timer.
    pub(crate) fn f_131eb8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let f = a0;
        self.ram.w32(f + 0x144, 0xffff_ffff);
        self.f_13bb94(f);
        self.ram.w32(f + 0x278, if a1 == 0 { 0 } else { 0xffff_ffff });
        if (a2 as i32) < 0 {
            self.f_147b80();
            self.ram.w32(f + 0x274, 0xffff_ffff);
        } else {
            let v = a2 << 8;
            self.ram.w32(f + 0x274, v);
            if v == 0 {
                let w = self.ram.r32(f + 0x13c) | 0x800;
                self.ram.w32(f + 0x13c, w);
                let opp = self.ram.r32(f + 0x24);
                if self.ram.r32(opp + 0x128) & 0x1000_0200 != 0x1000_0200 || self.ram.r32(opp + 0x13c) & 0x20 == 0 {
                    self.ram.w32(f + 0x144, 0);
                }
            }
        }
        let t = if (a3 as i32) < 0 { 0xffff_ffff } else { a3 << 8 };
        self.ram.w32(f + 0x270, t);
        let v = self.ram.r32(f + 0x274);
        self.ram.w32(f + 0x814, v);
    }

    /// 0x131f90: the fighter's four queued move numbers (+0x7f4..+0x800) cleared to -1.
    pub(crate) fn f_131f90(&mut self, a0: u32) {
        for o in [0x7f4, 0x7f8, 0x7fc, 0x800] {
            self.ram.w32(a0 + o, 0xffff_ffff);
        }
    }

    /// 0x1321a0: the fighter's landing / guard sounds: with a2 its character's sound from the form's table
    /// (0x1f5d80 human, 0x1f5de0 beast); else, in state +0x138 0x8000000 with a1 bit 0x4000000, the step sound
    /// (0x11a / 0x11b) and the character's sound from 0x1f5d40 / 0x1f5d60 / 0x1f5da0.
    pub(crate) fn f_1321a0(&mut self, a0: u32, a1: u32, a2: u32) {
        let f = a0;
        let ch = |m: &Machine, t: u32| -> i32 {
            let c = m.ram.ri16(f + 0xe) as i32;
            m.ram.ri16(((c << 1) as u32).wrapping_add(t)) as i32
        };
        let s;
        if a2 != 0 {
            let t = if self.ram.r16(f + 0x12) & 0xf != 0 { 0x001f_5de0 } else { 0x001f_5d80 };
            s = ch(self, t);
            if s < 0 {
                return;
            }
        } else {
            let st = self.ram.r32(f + 0x138);
            if st & 0x0800_0000 == 0 {
                return;
            }
            if a1 & 0x0400_0000 == 0 {
                return;
            }
            if self.ram.r16(f + 0x12) & 0xf == 0 {
                if st & 0x400 == 0 {
                    s = ch(self, 0x001f_5d40);
                    self.f_1c5128(0x300, 0x11a);
                } else {
                    s = ch(self, 0x001f_5d60);
                    self.f_1c5128(0x300, 0x11b);
                }
            } else {
                if self.ram.r32(f + 0x138) & 0x400 == 0 {
                    self.f_1c5128(0x300, 0x11a);
                } else {
                    self.f_1c5128(0x300, 0x11b);
                }
                s = ch(self, 0x001f_5da0);
            }
            if s < 0 {
                return;
            }
        }
        // 5 frames late (0x13230c / 0x132324)
        if s & 0xf00 == 0x200 {
            let n = (self.ram.ri16(f + 4) as i32) << 8;
            self.f_1c5128_4(0x300, s.wrapping_add(n) as u32, 0x7f00, 5);
        } else {
            self.f_1c5128_4(0x300, s as u32, 0x7f00, 5);
        }
    }

    /// 0x1323a0: the fighter's beast-change voice (its character's sound from 0x1f5e00) and the roar 0x204.
    pub(crate) fn f_1323a0(&mut self, a0: u32) {
        let f = a0;
        let c = self.ram.ri16(f + 0xe) as i32;
        let at = ((c << 1) as u32).wrapping_add(0x001f_5e00);
        let s = self.ram.r16(at);
        if s & 0xf00 == 0x200 {
            let n = (self.ram.ri16(f + 4) as i32) << 8;
            self.f_1c5128(0x300, (s as i16 as i32).wrapping_add(n) as u32);
        } else {
            let s = self.ram.ri16(at) as i32 as u32;
            self.f_1c5128(0x300, s);
        }
        // the roar 0x14 frames late (0x13243c)
        let n = ((self.ram.ri16(f + 4) as i32) << 8).wrapping_add(0x204);
        self.f_1c5128_4(0x300, n as u32, 0x7f00, 0x14);
    }

    /// 0x132538: debug print of the fighter's rate and move numbers ("RATE ...": +0x21c +0x220 +0x224 +0x228
    /// +0x230).
    pub(crate) fn f_132538(&mut self, a0: u32) {
        let _ = a0;
        self.f_10feb0(0x001f_e5c8);
    }

    /// 0x132570: debug print of the fighter's attack, counters, hit and reversal fields ("ATK", "CNT", "DIR",
    /// "REV": +0x234.. +0x290).
    pub(crate) fn f_132570(&mut self, a0: u32) {
        let _ = a0;
        self.f_10feb0(0x001f_e5f0);
        self.f_10feb0(0x001f_e608);
        self.f_10feb0(0x001f_e630);
        self.f_10feb0(0x001f_e658);
    }

    /// 0x1325f4: debug print of the fighter's guard / down / throw fields ("GURD", "GET": +0x294.. +0x2b4, +0x23c).
    pub(crate) fn f_1325f4(&mut self, a0: u32) {
        let _ = a0;
        self.f_10feb0(0x001f_e668);
        self.f_10feb0(0x001f_e698);
    }

    /// 0x13266c: debug print of one of the fighter's flag words (a1 0..5: +0x128 +0x12c +0x130 +0x134 +0x138
    /// +0x13c): its header, the name of each bit set (the tables at 0x1f5e80 + 0x80 * a1), the line's end.
    pub(crate) fn f_13266c(&mut self, a0: u32, a1: u32) {
        if a1 >= 6 {
            return;
        }
        // the jump table at 0x1fe8a0: (header, word, names)
        let (head, off, names) = [
            (0x0020_cb30, 0x128, 0x001f_5e80),
            (0x0020_cb48, 0x12c, 0x001f_5f00),
            (0x0020_cb50, 0x130, 0x001f_5f80),
            (0x0020_cb58, 0x134, 0x001f_6000),
            (0x0020_cb60, 0x138, 0x001f_6080),
            (0x0020_cb68, 0x13c, 0x001f_6100),
        ][a1 as usize];
        self.f_10feb0(head);
        let mut w = self.ram.r32(a0 + off);
        for i in 0..32u32 {
            if w & 1 != 0 {
                let _name = self.ram.r32(names + (i << 2));
                self.f_10feb0(0x0020_cb38);
            }
            w >>= 1;
        }
        self.f_10feb0(0x0020_cb40);
    }

    /// 0x1328e4: the debug frame-data display: each move's startup / active / recovery frames recorded per player
    /// (rows at 0x20ea40, up to 11), then printed with its hit data and flags; the player's recording state follows
    /// the fighter (0 idle, 1 attacking, 2 waiting, -1 recovering).
    pub(crate) fn f_1328e4(&mut self, a0: u32) {
        let f = a0;
        let pid = self.ram.ri16(f + 4) as i32;
        if self.ram.r32(f + 0x110) == 0 {
            return;
        }
        let mot = self.ram.r32(f + 0x114);
        if mot == 0 || self.ram.r32(mot + 0x20) == 0 {
            return;
        }
        let p2 = (pid << 1) as u32;
        let p4 = (pid << 2) as u32;
        let row = |i: i32| FD_ROWS.wrapping_add((i.wrapping_mul(0xc)).wrapping_add(pid.wrapping_mul(0x84)) as u32);
        if self.ram.ri16(0x001f_4058) != 0 {
            let pad = 0x001f_4c30u32.wrapping_add((pid << 6) as u32);
            if self.ram.r16(pad + 0xc) & 0x10 != 0 {
                let a = FD_PRESS.wrapping_add(p2);
                let v = self.ram.r16(a).wrapping_add(1);
                self.ram.w16(a, v);
            }
        }
        if self.ram.ri16(0x001f_4058) == 0 {
            let a = FD_FRAMES.wrapping_add(p4);
            let v = self.ram.r16(a).wrapping_add(1);
            self.ram.w16(a, v);
        }
        // record the move's row
        let mut record = false;
        if self.ram.ri16(FD_STATE.wrapping_add(p2)) >= 0 {
            let d = self.ram.ri32(f + 0x278);
            if d == -1 {
                record = self.ram.r64(f + 0x270) != 0;
            } else {
                record = d == 0;
            }
        }
        if record {
            let cnt = FD_COUNT.wrapping_add(p4);
            let s1: i32 = if self.ram.ri16(FD_STATE.wrapping_add(p2)) == 0 {
                self.ram.w16(cnt, 0);
                0
            } else {
                let c = self.ram.ri16(cnt);
                if c < 10 {
                    let n = (c as u16).wrapping_add(1);
                    self.ram.w16(cnt, n);
                    n as i16 as i32
                } else {
                    c as i32
                }
            };
            let e = row(s1);
            let start = self.ram.ri32(f + 0x274) / 256;
            self.ram.w16(e, start as u16);
            let s3 = start as i16 as i32;
            let act = (self.ram.ri32(f + 0x270) / 256).wrapping_sub(s3 & 0xffff);
            self.ram.w16(e + 2, act as u16);
            let s4 = act as i16 as i32;
            if self.ram.ri16(FD_STATE.wrapping_add(p2)) == 2 {
                let m = self.ram.r32(f + 0x114);
                let a = self.f_179fc4(self.ram.rf32(self.ram.r32(m + 0x20) + 0xc)) as i32;
                let m = self.ram.r32(f + 0x114);
                let b = self.f_179fc4(self.ram.rf32(m + 0x10)) as i32;
                let r = a.wrapping_sub(b).wrapping_sub(s3).wrapping_sub(s4) as u16;
                self.ram.w16(e + 4, r);
                self.ram.w16(e + 8, r);
                let prev = row(s1 - 1);
                let x = (self.ram.ri16(e + 4) as i32).wrapping_add(s3).wrapping_add(s4) as u32 & 0xffff;
                let y = (self.ram.r16(prev + 4) as u32).wrapping_sub(x) as u16;
                self.ram.w16(prev + 4, y);
                self.ram.w16(prev + 8, y);
            } else {
                let m = self.ram.r32(f + 0x114);
                let a = self.f_179fc4(self.ram.rf32(self.ram.r32(m + 0x20) + 0xc)) as i32;
                let r = a.wrapping_sub(s3).wrapping_sub(s4) as u16;
                let e = row(s1);
                self.ram.w16(e + 4, r);
                self.ram.w16(e + 8, r);
                if s1 != 0 {
                    let prev = row(s1 - 1);
                    let y = self.ram.r16(FD_FRAMES.wrapping_add(p4)).wrapping_sub(self.ram.r16(prev)).wrapping_sub(self.ram.r16(prev + 2));
                    self.ram.w16(prev + 8, y);
                }
            }
            self.ram.w16(FD_FRAMES.wrapping_add(p4), 0);
            let e = row(s1);
            let v = self.ram.r16(f + 0x280);
            self.ram.w16(e + 0xa, v);
            let v = self.ram.r16(f + 0x288);
            self.ram.w16(e + 6, v);
            let fl = FD_FLAGS.wrapping_add(((s1 << 3).wrapping_add(pid.wrapping_mul(0x58))) as u32);
            let v = self.ram.r32(f + 0x134) as u64;
            self.ram.w64(fl, v);
        }
        // print the rows
        self.f_10feb0(0x001f_e768);
        let mut d0: i64 = 0; // the run of rows within the combo window
        let mut c8: i64 = 0; // the last row's window
        let mut c0: i64 = 0; // the frames summed
        let cnt = FD_COUNT.wrapping_add(p4);
        let press = FD_PRESS.wrapping_add(p2);
        if self.ram.ri16(cnt) >= 0 {
            let mut s6: i64 = 0;
            loop {
                let i = s6 as i32;
                let e = row(i);
                // muldi / divdi (0x1e8510, 0x1e73c8): v * (10 - min(n, 9)) / 10, 1 when 0
                let scaled = |v: i64, n: i64| -> i64 {
                    let k = 10 - if n < 10 { n } else { 9 };
                    let q = (v * k) / 10;
                    if q != 0 {
                        q
                    } else {
                        1
                    }
                };
                let mut s0: i64 = 0;
                let mut s4: i64 = 0;
                if self.ram.r16(press) & 1 == 0 {
                    s4 = self.ram.ri16(e + 6) as i64;
                    s0 = self.ram.ri16(e + 0xa) as i64;
                    if s4 == s0 {
                        self.f_10feb0(0x001f_e788);
                    } else {
                        self.f_10feb0(0x001f_e7b0);
                    }
                } else {
                    self.f_10feb0(0x001f_e7d8);
                    let mut plain = true;
                    if s6 != 0 {
                        let prev = row(i - 1);
                        let reach = (self.ram.ri16(prev + 2) as i64) + (self.ram.ri16(prev + 8) as i64 - 1) + self.ram.ri16(e) as i64;
                        if reach < c8 {
                            d0 += 1;
                            if self.ram.ri16(e + 6) == 0 {
                                s0 = 0;
                                s4 = 0;
                            } else {
                                s4 = scaled(self.ram.ri16(e + 6) as i64, d0);
                                s0 = scaled(self.ram.ri16(e + 0xa) as i64, d0);
                            }
                            if s4 != s0 {
                                self.f_10feb0(0x001f_e800);
                            } else {
                                self.f_10feb0(0x001f_e7f0);
                            }
                            plain = false;
                        } else if self.ram.ri16(prev + 2) >= 2 {
                            let r = self.ram.ri16(prev + 8) as i64 + self.ram.ri16(e) as i64;
                            if r < c8 {
                                d0 += 1;
                                s4 = scaled(self.ram.ri16(e + 6) as i64, d0);
                                s0 = scaled(self.ram.ri16(e + 0xa) as i64, d0);
                                if s4 != s0 {
                                    self.f_10feb0(0x001f_e820);
                                } else {
                                    self.f_10feb0(0x001f_e810);
                                }
                                plain = false;
                            }
                        }
                    }
                    if plain {
                        d0 = 0;
                        s4 = self.ram.ri16(e + 6) as i64;
                        s0 = self.ram.ri16(e + 0xa) as i64;
                        if s4 == s0 {
                            self.f_10feb0(0x001f_e830);
                        } else {
                            self.f_10feb0(0x001f_e840);
                        }
                    }
                }
                c0 += s0;
                let dmg = self.ram.ri16(e + 6) as i64;
                let a = (dmg / 2 + 5).clamp(10, 24);
                let b = ((dmg * 3) / 4 + 6).clamp(13, 120);
                let _ = (a, b);
                self.f_10feb0(0x001f_e850);
                if self.ram.r16(press) & 1 == 0 {
                    s4 = self.ram.ri16(e + 6) as i64;
                }
                c8 = s4 + 6;
                if c8 <= 15 {
                    c8 = 16;
                }
                self.f_10feb0(0x0020_cb70);
                let w = (s4 * 0x99) / 128 + 6;
                let _ = if w > 15 { w } else { 16 };
                self.f_10feb0(0x0020_cb70);
                self.f_10feb0(0x0020_cb78);
                let fl = FD_FLAGS.wrapping_add(((i << 3).wrapping_add(pid.wrapping_mul(0x58))) as u32);
                let s3 = self.ram.r64(fl);
                if s3 & 0x40 != 0 {
                    self.f_10feb0(0x0020_ca58);
                }
                if s3 & 0x80 != 0 {
                    self.f_10feb0(0x0020_ca40);
                }
                if s3 & 0x100 != 0 {
                    self.f_10feb0(0x0020_cb80);
                }
                if s3 & 0x20000 != 0 {
                    self.f_10feb0(0x0020_cb88);
                }
                let names: [u32; 7] = if s3 & 0x10000 != 0 {
                    [0x0020_cb90, 0x0020_cb98, 0x0020_cba0, 0x0020_cba8, 0x0020_cbb0, 0x0020_cbb8, 0x0020_cbc0]
                } else {
                    [0x0020_cbd0, 0x0020_cbd8, 0x0020_cbe0, 0x0020_cbe8, 0x0020_cbf0, 0x0020_cbf8, 0x0020_cc00]
                };
                for (bit, at) in [0x80000u64, 0x100000, 0x200000, 0x400000, 0x800000, 0x1000000, 0x4000000].iter().zip(names) {
                    if s3 & bit != 0 {
                        self.f_10feb0(at);
                    }
                }
                if s3 & 0xffff_ffff_8000_0000 != 0 {
                    self.f_10feb0(0x0020_cc10);
                }
                self.f_10feb0(0x0020_cb40);
                s6 += 1;
                if (self.ram.ri16(cnt) as i64) < s6 {
                    break;
                }
            }
        }
        let _ = c0;
        self.f_10feb0(0x001f_e860);
        let st = FD_STATE.wrapping_add(p2);
        if self.ram.ri32(f + 0x128) >= 0 {
            self.ram.w16(st, 0);
        } else if self.ram.r64(f + 0x270) != 0 {
            self.ram.w16(st, 0xffff);
        } else if self.ram.ri32(f + 0x278) == -1 {
            self.ram.w16(st, 2);
        } else {
            self.ram.w16(st, 1);
        }
    }

    /// 0x133570: the fighter's model slots 0x61, 0x64 (and 6 in state +0x12c 0x10000, else slot 6 released)
    /// attached (bit 8, their matrix pointer at +0x38) to the opponent's slot 6 matrix, or to 0x1f4520 without one.
    pub(crate) fn f_133570(&mut self, a0: u32) {
        let f = a0;
        let mut target = 0x001f_4520;
        let opp = self.ram.r32(f + 0x24);
        if opp != 0 {
            let oobj = self.ram.r32(opp + 0x110);
            if oobj != 0 {
                let i = self.f_16e40c(oobj, 6);
                let oobj = self.ram.r32(self.ram.r32(f + 0x24) + 0x110);
                target = (i << 6).wrapping_add(self.ram.r32(oobj + 0x1c)).wrapping_add(0x30);
            }
        }
        let attach = |m: &mut Machine, i: u32| {
            let obj = m.ram.r32(f + 0x110);
            let a = i.wrapping_mul(0xb0).wrapping_add(m.ram.r32(obj + 0x14));
            let v = m.ram.r32(a) | 8;
            m.ram.w32(a, v);
            let obj = m.ram.r32(f + 0x110);
            let b = i.wrapping_mul(0x70).wrapping_add(m.ram.r32(obj + 0x18));
            m.ram.w32(b + 0x38, target);
        };
        let obj = self.ram.r32(f + 0x110);
        let i = self.f_16e40c(obj, 0x61);
        if (i as i32) >= 0 {
            attach(self, i);
        }
        let obj = self.ram.r32(f + 0x110);
        let i = self.f_16e40c(obj, 0x64);
        if (i as i32) >= 0 {
            attach(self, i);
        }
        let obj = self.ram.r32(f + 0x110);
        if self.ram.r32(f + 0x12c) & 0x10000 != 0 {
            let i = self.f_16e40c(obj, 6);
            if (i as i32) >= 0 {
                attach(self, i);
            }
        } else {
            let i = self.f_16e40c(obj, 6);
            if (i as i32) >= 0 {
                let obj = self.ram.r32(f + 0x110);
                let a = i.wrapping_mul(0xb0).wrapping_add(self.ram.r32(obj + 0x14));
                let v = self.ram.r32(a) & 0xffff_fff7;
                self.ram.w32(a, v);
            }
        }
    }

    /// 0x133704: the buffered special move (+0x504) taken when the input bits +0x500 allow it in the fighter's
    /// state: its move number + 0x90, else -1 (and +0x13c flag 0x100 from +0x500 bit 0x100000 dropped).
    pub(crate) fn f_133704(&mut self, a0: u32) -> u32 {
        let f = a0;
        if self.ram.r32(f + 0x500) & 0x10_0000 != 0 {
            let v = self.ram.r32(f + 0x13c) | 0x100;
            self.ram.w32(f + 0x13c, v);
        }
        let inp = |m: &Machine| m.ram.r32(f + 0x500);
        let take = if self.ram.r32(f + 0x12c) & 0x800 != 0 && inp(self) & 0x10 != 0 {
            true
        } else if self.ram.r32(f + 0x128) & 0x800 != 0 {
            if inp(self) & 4 != 0 {
                true
            } else {
                inp(self) & 8 != 0
            }
        } else if self.ram.r32(f + 0x128) & 0x10 != 0 {
            inp(self) & 2 != 0
        } else {
            inp(self) & 1 != 0
        };
        if !take {
            let v = self.ram.r32(f + 0x13c) & 0xffff_feff;
            self.ram.w32(f + 0x13c, v);
            return 0xffff_ffff;
        }
        let m = self.ram.ri16(f + 0x504) as i32;
        self.ram.w16(f + 0x504, 0xffff);
        self.f_13ea54(f);
        self.f_138960(f);
        m.wrapping_add(0x90) as u32
    }

    /// 0x1337f0: the fighter's form slot chosen (+0x818: 1 human, 2, 4, 8 the beast forms) for a1 (-1..5): the
    /// hyper beast (8) needs the full gauge +0x264 0x3bff and the buttons, with its voice (0x1323a0).
    pub(crate) fn f_1337f0(&mut self, a0: u32, a1: u32) {
        let f = a0;
        // the jump table at 0x1fe8f0, by a1 + 1
        match a1.wrapping_add(1) {
            0 => {
                let v = if self.ram.r32(f + 0x264) == 0x3bff { 8 } else { 4 };
                self.ram.w32(f + 0x818, v);
            }
            1 | 3 => self.ram.w32(f + 0x818, 4),
            2 => self.ram.w32(f + 0x818, 2),
            4 => self.ram.w32(f + 0x818, 8),
            5 => {
                if self.ram.r32(f + 0x264) == 0x3bff && self.ram.r16(f + 0x36e) & 8 != 0 && self.ram.r16(f + 0x374) & 0xc0 != 0 {
                    self.ram.w32(f + 0x818, 8);
                    self.f_1323a0(f);
                } else {
                    self.ram.w32(f + 0x818, 4);
                }
            }
            6 => {
                if self.ram.r32(f + 0x818) & 8 != 0 {
                    return;
                }
                if self.ram.r32(f + 0x264) != 0x3bff {
                    return;
                }
                let b = self.ram.r16(f + 0x374);
                if b & 8 == 0 || b & 0xc0 == 0 {
                    return;
                }
                self.ram.w32(f + 0x818, 8);
                self.f_1323a0(f);
            }
            _ => {}
        }
    }

    /// 0x1338f0: the fighter's form (human / beast, a1 the form word or -1 to keep the slot) made current: its form
    /// record (+0x2c human, +0x64 / +0x9c / +0xd4 by +0x818) at +0x10c with its rates, the model object at +0x110
    /// and the motion at +0x114 (the old ones' pose and motion handed over), its two tasks swapped (0x125e60).
    pub(crate) fn f_1338f0(&mut self, a0: u32, a1: u32) {
        let f = a0;
        let old_obj = self.ram.r32(f + 0x110);
        let old_mot = self.ram.r32(f + 0x114);
        if (a1 as i32) >= 0 {
            self.ram.w16(f + 0x12, a1 as u16);
        } else {
            let v = self.ram.r16(f + 0x12) & 0xf0;
            self.ram.w16(f + 0x12, if v != 0 { v | 1 } else { v });
        }
        // the form record; the program leaves it unset (its caller's s1) when +0x818 has none of bits 0..3: the
        // human record is the port's choice there
        let mut rec = f + 0x2c;
        let mut slot: u16 = 0;
        let mut human = false;
        if self.ram.r16(f + 0x12) & 0xf0 != 0 {
            if self.ram.r32(f + 0x818) & 1 != 0 {
                self.f_1337f0(f, 0);
                human = self.ram.r32(f + 0x818) & 1 != 0;
            }
        } else if self.ram.r32(f + 0x818) & 1 != 0 {
            human = true;
        } else {
            self.ram.w32(f + 0x818, 1);
            human = true;
        }
        if human {
            rec = f + 0x2c;
            slot = 0;
        }
        if self.ram.r32(f + 0x818) & 2 != 0 {
            rec = f + 0x64;
            slot = 0x10;
        }
        if self.ram.r32(f + 0x818) & 4 != 0 {
            rec = f + 0x9c;
            slot = 0x20;
        }
        if self.ram.r32(f + 0x818) & 8 != 0 {
            rec = f + 0xd4;
            slot = 0x30;
        }
        let v = (self.ram.r16(f + 0x12) & 0xf) | slot;
        self.ram.w16(f + 0x12, v);
        self.ram.w32(f + 0x10c, rec);
        let v = (self.ram.r32(f + 0x818) & 0xf) | self.ram.r32(rec);
        self.ram.w32(f + 0x818, v);
        let d = self.ram.ri32(rec + 0x24);
        let q = if d == 0 { 0 } else { 0x100i32.wrapping_div(d) };
        self.ram.wi32(f + 0x24c, q.wrapping_add(1));
        for (o, r) in [(0x81c, 0x28), (0x820, 0x2c), (0x824, 0x30), (0x828, 0x34)] {
            let v = self.ram.r32(rec + r);
            self.ram.w32(f + o, v);
        }
        match self.ram.r32(GP_6900) {
            5 => {
                let v = self.ram.r32(rec + 0x2c) << 1;
                self.ram.w32(f + 0x820, v);
            }
            6 => {
                if self.ram.ri32(f + 0x820) >= 2 {
                    let v = self.ram.ri32(rec + 0x2c) / 2;
                    self.ram.wi32(f + 0x820, v);
                }
            }
            _ => {}
        }
        let mut s1 = if self.ram.r16(f + 0x12) & 0xf == 0 { f + 0x2c } else { f + 0x64 };
        if self.ram.r32(s1 + 8) == 0 {
            s1 = f + 0x64;
        }
        let t = self.ram.r32(f + 0x154);
        if t != 0 {
            self.f_125e60(t, 0);
        }
        let t = self.ram.r32(f + 0x158);
        if t != 0 {
            self.f_125e60(t, 0);
        }
        let v = self.ram.r32(s1 + 8);
        self.ram.w32(f + 0x110, v);
        let v = self.ram.r32(s1 + 0x1c);
        self.ram.w32(f + 0x154, v);
        let v = self.ram.r32(s1 + 0x20);
        self.ram.w32(f + 0x158, v);
        let v = self.ram.r32(s1 + 0x14);
        self.ram.w32(f + 0x114, v);
        let m = self.ram.r32(self.ram.r32(f + 0x1c) + 0x18);
        let v = self.ram.r32(f + 0x10c);
        self.ram.w32(m + 0x28, v);
        let m = self.ram.r32(self.ram.r32(f + 0x1c) + 0x18);
        let v = self.ram.r32(s1 + 8);
        self.ram.w32(m + 0x24, v);
        let m = self.ram.r32(self.ram.r32(f + 0x1c) + 0x18);
        let v = self.ram.r32(s1 + 0x14);
        self.ram.w32(m + 0x20, v);
        let t = self.ram.r32(f + 0x154);
        if t != 0 {
            self.f_125e60(t, 1);
        }
        let t = self.ram.r32(f + 0x158);
        if t != 0 {
            self.f_125e60(t, 1);
        }
        if old_obj != 0 {
            let obj = self.ram.r32(f + 0x110);
            self.f_16e2a0(obj, old_obj, 4);
            let mot = self.ram.r32(f + 0x114);
            self.f_177a34(mot, old_mot, 4, 8, 0x15);
            let obj = self.ram.r32(f + 0x110);
            self.f_18e5cc(obj);
        }
    }

    /// 0x133ba0: the fighter back to human form (a1 flags: 0x10 force, 2 no sound, 1 keep the beast task, 4 keep
    /// the gauge; a2 the sound): its form made current again; a1 < 0 the human form with the gauge at least 0x1e00.
    pub(crate) fn f_133ba0(&mut self, a0: u32, a1: u32, a2: u32) {
        let f = a0;
        if (a1 as i32) < 0 {
            self.ram.w32(f + 0x818, 1);
            self.f_1338f0(f, 0);
            if self.ram.ri32(f + 0x264) < 0x1e00 {
                self.ram.w32(f + 0x264, 0x1e00);
            }
            return;
        }
        let v = self.ram.r32(f + 0x13c) & 0xffff_7fff;
        self.ram.w32(f + 0x13c, v);
        let form = self.ram.r16(f + 0x12);
        if form & 0xf0 == 0 {
            return;
        }
        if a1 & 0x10 == 0 {
            if form as i16 as i32 / 16 == 3 && self.ram.r32(f + 0x130) & 0x0081_0001 == 0 {
                return;
            }
        }
        if a1 & 2 == 0 && self.ram.r16(f + 0x12) & 0xf != 0 {
            if a2 == 0 {
                self.f_1c5128(0x300, 0x12b);
            } else {
                self.f_1c5128(0x300, 0x12c);
            }
        }
        if a1 & 1 == 0 && self.ram.r16(f + 0x12) & 0xf != 0 {
            self.f_1476a8(f);
        }
        let v = self.ram.r32(f + 0x244);
        self.ram.w32(f + 0x248, v);
        if a1 & 4 == 0 {
            let v = if self.ram.ri16(f + 0x12) as i32 / 16 == 3 { 0xffff_fffe } else { 0 };
            self.ram.w32(f + 0x264, v);
        }
        self.ram.w32(f + 0x818, 1);
        self.ram.w32(f + 0x268, 0);
        self.f_1338f0(f, 0);
        self.f_138960(f);
        self.f_13ea54(f);
        self.f_13ea7c(f, 0);
    }

    /// 0x133d4c: the hyper beast form ended (message -0x20, back to human) when nothing holds it (+0x130 0x810001,
    /// 0x13d6b0): 1 when it did.
    pub(crate) fn f_133d4c(&mut self, a0: u32) -> u32 {
        let f = a0;
        if self.ram.r32(f + 0x130) & 0x0081_0001 != 0 {
            return 0;
        }
        if self.f_13d6b0(f) != 0 {
            return 0;
        }
        if self.ram.ri16(f + 0x12) as i32 / 16 != 3 {
            return 0;
        }
        self.f_1317b8(f, 0xffff_ffe0, 0);
        self.f_133ba0(f, 0x10, 0);
        1
    }

    /// 0x133df0: the throw check (0x13e170) when the fighter may throw: 0 when the throw holds (the opponent
    /// attacking, still in its start-up, the fighter close enough), else -1 (the throw dropped with 0x13e1c4).
    pub(crate) fn f_133df0(&mut self, a0: u32) -> u32 {
        let f = a0;
        if self.ram.r32(f + 0x12c) & 0x0200_0000 != 0 {
            return 0xffff_ffff;
        }
        if self.ram.r32(f + 0x128) & 0x200 == 0 {
            if self.ram.r64(f + 0x128) & 0x4000_0000_1000_0000 != 0 {
                return 0xffff_ffff;
            }
        }
        let v = self.ram.r32(GP_72DC).wrapping_add(1);
        self.ram.w32(GP_72DC, v);
        let r = self.f_13e170(f);
        if r == 0 {
            return 0xffff_ffff;
        }
        let opp = self.ram.r32(f + 0x24);
        let end = self.ram.ri32(opp + 0x274);
        if self.ram.ri32(opp + 0x128) < 0 && end >= 0 && end < (self.ram.ri16(0x001f_4ba8) as i32).wrapping_mul(self.ram.ri32(opp + 0x21c)) && self.ram.ri32(opp + 0x278) <= 0 {
            let d = self.ram.rf32(f + 0x1a8) as f64;
            if d < f64::from_bits(self.ram.r64(0x001f_e910)) {
                if self.ram.r32(f + 0x128) & 0x200 == 0 && r != 2 {
                    self.f_13e1c4(f);
                    return 0xffff_ffff;
                }
                let opp = self.ram.r32(f + 0x24);
                return if self.ram.r32(opp + 0x280) != 0 { 0 } else { 0xffff_ffff };
            }
        }
        self.f_13e1c4(f);
        0xffff_ffff
    }

    /// 0x133f2c: the fighter's guard flags (+0x12c bit 1, and bit 2 for a low guard) from its guard button and
    /// back direction, when it may guard (not in game mode 2).
    pub(crate) fn f_133f2c(&mut self, a0: u32) {
        let f = a0;
        let mode = self.ram.r32(GP_6900);
        if mode != 0 && mode == 2 {
            return;
        }
        let b = self.ram.r16(f + 0x36e);
        if b & 0x400 == 0 {
            return;
        }
        if self.ram.r32(f + 0x130) & 0x0100_0000 != 0 {
            return;
        }
        if self.ram.r32(f + 0x12c) & 0x1400 != 0x1000 {
            return;
        }
        let dir = self.ram.r32(GP_5F98);
        if dir & 0x2000 != 0 {
            return;
        }
        if b & 0x10 != 0 {
            if self.ram.r32(f + 0x124) & 1 != 0 || dir & 0x8000 != 0 {
                let v = self.ram.r32(f + 0x12c) | 2;
                self.ram.w32(f + 0x12c, v);
            }
        }
        let v = self.ram.r32(f + 0x12c) | 1;
        self.ram.w32(f + 0x12c, v);
    }

    /// 0x133fcc: the fighter's guard taken: the throw check first (0x133df0, its result when not 0), else the guard
    /// move 0x24 (0x25 crouching), its flags from the opponent's hit, the beast gauge +0x268 raised.
    pub(crate) fn f_133fcc(&mut self, a0: u32) -> u32 {
        let f = a0;
        self.f_133f2c(f);
        let r = self.f_133df0(f);
        if r != 0 {
            return r;
        }
        let v = self.ram.r32(f + 0x13c) & 0xffff_ffdf;
        self.ram.w32(f + 0x13c, v);
        self.ram.w32(f + 0x2b8, 0);
        let opp = self.ram.r32(f + 0x24);
        if self.ram.r32(opp + 0x13c) & 0x800 != 0 {
            self.ram.w32(f + 0x2b8, 1);
        }
        let opp = self.ram.r32(f + 0x24);
        if self.ram.ri32(opp + 0x144) >= 0 {
            self.ram.w32(opp + 0x144, 0xffff_ffff);
        }
        let opp = self.ram.r32(f + 0x24);
        if self.ram.r32(opp + 0x27c) != 0 {
            let v = self.ram.r32(f + 0x13c) | 8;
            self.ram.w32(f + 0x13c, v);
        } else {
            let a = self.ram.ri32(opp + 0x284).wrapping_abs();
            if (a.wrapping_sub(0x2aab) as u32) >= 0x2aaa {
                let v = self.ram.r32(f + 0x13c) & 0xffff_fff7;
                self.ram.w32(f + 0x13c, v);
            }
        }
        let mut m = 0x24;
        if self.ram.r32(f + 0x128) & 0x800 != 0 {
            m = 0x25;
            if self.ram.rf32(f + 0x1c4) == 0.0 {
                self.ram.w32(f + 0x1c4, 0x3efa_0000);
            }
        }
        if self.ram.r16(f + 0x12) & 0xf == 0 && self.ram.r32(f + 0x220) != m {
            let v = self.ram.r32(f + 0x268).wrapping_add(0x168);
            self.ram.w32(f + 0x268, v);
        }
        m
    }

    /// 0x1340fc: the move the fighter's pending flags ask for: a queued special (+0x13c 0x400000), a reversal end
    /// (0x800000), a recovery roll (0x7e / 0x7f) or +0x230, or -2 for none; else +0x220.
    pub(crate) fn f_1340fc(&mut self, a0: u32) -> u32 {
        let f = a0;
        let w = self.ram.r32(f + 0x13c);
        if w & 0x40_0000 != 0 {
            self.ram.w32(f + 0x13c, w & 0xffbf_ffff);
            if self.ram.ri16(f + 0x14c) == 0 {
                self.ram.w16(f + 0x14e, 0);
            }
            let m = self.ram.ri16(f + 0x7dc) as i32;
            self.ram.wi32(GP_5F9C, m);
            self.ram.w16(f + 0x7dc, 0xffff);
            self.ram.w16(f + 0x7e4, 0xffff);
            self.f_13ea54(f);
            self.f_138960(f);
            return self.ram.r32(GP_5F9C).wrapping_add(0x90);
        }
        if w & 0x80_0000 != 0 {
            self.ram.w32(f + 0x2ac, 0);
            self.ram.w32(f + 0x2b0, 0);
            self.ram.w32(f + 0x13c, w & 0xff7f_ffff);
            if w & 0x8000 != 0 {
                self.f_133ba0(f, 0, 0);
            } else {
                self.f_13ea54(f);
                self.f_138960(f);
            }
            self.f_1317b8(f, 0xffff_fff6, 0);
            return (self.ram.ri16(f + 0x7e6) as i32).wrapping_add(0x10e0) as u32;
        }
        let roll = |m: &mut Machine, w: u32, n: u32| -> u32 {
            m.ram.w32(f + 0x13c, w & 0xfbff_ffff);
            let v = m.ram.r32(f + 0x21c).wrapping_mul(0x26);
            m.ram.w32(f + 0x2a4, v);
            m.f_13ea54(f);
            m.f_13ea7c(f, 0);
            n
        };
        let pending = |m: &mut Machine, w: u32| -> u32 {
            m.ram.w32(f + 0x13c, w & 0xfff7_ffff);
            let v = m.ram.r32(f + 0x230);
            m.ram.w32(GP_5FA0, v);
            v
        };
        let asked = |m: &mut Machine| -> u32 {
            let v = m.ram.r32(f + 0x12c) & 0xfbff_ffff;
            m.ram.w32(f + 0x12c, v);
            m.ram.r32(f + 0x220)
        };
        if self.ram.r32(f + 0x128) & 0x4000_0000 != 0 {
            let w = self.ram.r32(f + 0x13c);
            if w & 0x400_0000 != 0 {
                return roll(self, w, 0x7f);
            }
            if w & 0x8_0000 != 0 {
                return pending(self, w);
            }
            if self.ram.r32(f + 0x12c) & 0x400_0000 != 0 {
                return 0xffff_fffe;
            }
            return asked(self);
        }
        if self.ram.r32(f + 0x128) & 0x10_0000 == 0 {
            return 0xffff_fffe;
        }
        let t = self.ram.r32(f + 0x2b0);
        if t != 0 {
            let v = t.wrapping_sub(0x100);
            self.ram.w32(f + 0x2b0, v);
            if (v as i32) < 0 {
                self.ram.w32(f + 0x2b0, 0);
            }
        }
        let w = self.ram.r32(f + 0x13c);
        if w & 0x400_0000 != 0 {
            return roll(self, w, 0x7e);
        }
        if w & 0x8_0000 != 0 {
            return pending(self, w);
        }
        asked(self)
    }

    /// 0x134320: the fighter's landing from a jump or a knock (+0x12c 0x4000000): the landing move chosen from its
    /// state (+0x138 bits, the direction +0xc, the knock kind) into 0x20df50, with the partner callbacks
    /// (0x139a78..0x139e98) for the tag states; -2 when not landing.
    pub(crate) fn f_134320(&mut self, a0: u32) -> u32 {
        let f = a0;
        let g = GP_5FA0;
        if self.ram.r32(f + 0x12c) & 0x400_0000 == 0 {
            return 0xffff_fffe;
        }
        let v = self.ram.r32(f + 0x12c) & 0xfbff_ffff;
        self.ram.w32(f + 0x12c, v);
        let v = self.ram.r32(f + 0x13c) & 0xfff7_efff;
        self.ram.w32(f + 0x13c, v);
        self.ram.w32(f + 0x224, 0xffff_ffff);
        self.f_147b80();
        if self.ram.r32(f + 0x13c) & 0x8000 != 0 {
            self.f_133ba0(f, 0, 0);
        } else {
            self.f_13ea54(f);
        }
        self.f_1317b8(f, 0xffff_ff00, 0);
        if self.ram.r32(f + 0x138) & 0x200_0000 != 0 {
            if self.ram.r32(f + 0x128) & 0x2_0000 != 0 {
                self.ram.w32(g, 0x69);
                return 0x69;
            }
            if self.ram.r32(f + 0x128) & 0x1_0000 != 0 {
                self.ram.w32(g, 0x6a);
                return 0x6a;
            }
        }
        if self.ram.r32(f) & 0x10 != 0 {
            let v = self.ram.r32(f + 0x12c) & 0xffdf_ffff;
            self.ram.w32(f + 0x12c, v);
            let s = self.ram.r32(f + 0x138);
            let call: Option<u32> = if s & 0x4000 != 0 || self.ram.r32(f + 0x138) & 0x800 != 0 {
                Some(0x139a78)
            } else if self.ram.r32(f + 0x138) & 0x1_0000 != 0 {
                Some(0x139c28)
            } else if self.ram.r32(f + 0x138) & 0x2000 != 0 {
                Some(0x139d20)
            } else if self.ram.r32(f + 0x138) & 0x4_0000 != 0 {
                Some(0x139e98)
            } else {
                None
            };
            match call {
                Some(fun) => {
                    let s = self.ram.r32(f + 0x138) | 0x80_0000;
                    self.ram.w32(f + 0x138, s);
                    let opp = self.ram.r32(f + 0x24);
                    match fun {
                        0x139a78 => self.f_139a78(opp, f),
                        0x139c28 => self.f_139c28(opp, f),
                        0x139d20 => self.f_139d20(opp, f),
                        _ => self.f_139e98(opp, f),
                    }
                }
                None => {
                    if self.ram.r16(f + 0x12) & 0xf0 != 0 {
                        let back = if self.ram.r32(f) & 0x4000 != 0 {
                            true
                        } else if self.f_13d6b0(f) == 0 {
                            true
                        } else {
                            self.ram.ri16(f + 0x12) as i32 / 16 == 3
                        };
                        if back {
                            self.f_133ba0(f, 0x10, 0);
                        }
                    }
                    self.ram.w32(f + 0x224, 0xffff_ffff);
                    self.ram.w32(g, 0x6c);
                    return 0x6c;
                }
            }
        }
        let s = self.ram.r32(f + 0x138);
        let check = if s & 0x200_0000 != 0 {
            true
        } else if s & 0x80_0000 != 0 && s & 0x5_6800 != 0 {
            true
        } else {
            self.ram.r32(f + 0x138) & 0x2000 != 0
        };
        if check && self.ram.r16(f + 0x12) & 0xf0 != 0 {
            if self.f_13d6b0(f) == 0 {
                self.f_133ba0(f, 0, 0);
            }
        }
        if self.ram.r32(f + 0x138) & 0x100_0000 != 0 {
            self.ram.w32(g, 0x6b);
            return 0x6b;
        }
        let s138 = |m: &Machine| m.ram.r32(f + 0x138);
        if s138(self) & 3 == 2 && self.ram.r16(f + 0x378) & 0x10 == 0 {
            self.ram.w32(g, 0x45);
        } else if self.ram.r32(f + 0x128) & 0x30 != 0 {
            if s138(self) & 0x10_0000 != 0 {
                self.ram.w32(g, 0x44);
            } else if s138(self) & 0x60_0000 != 0 {
                self.ram.w32(g, 0x43);
            }
        } else if s138(self) & 0x10_0000 != 0 {
            self.ram.w32(g, 0x42);
        } else if s138(self) & 0x20_0000 != 0 {
            self.ram.w32(g, 0x41);
        } else if s138(self) & 0x40_0000 != 0 {
            self.ram.w32(g, 0x40);
        }
        let s = s138(self);
        if s & 0x800 != 0 {
            if self.ram.r32(f + 0x12c) & 0x10_0000 != 0 {
                match s & 0xc {
                    4 => self.ram.w32(g, 0x58),
                    8 => self.ram.w32(g, 0x59),
                    _ => {}
                }
            } else {
                match s138(self) & 0xc {
                    4 => self.ram.w32(g, 0x59),
                    8 => self.ram.w32(g, 0x58),
                    _ => {}
                }
            }
        }
        let s = s138(self);
        if s & 0x1000 != 0 {
            self.ram.w32(g, if s & 3 == 2 { 0x53 } else { 0x4f });
        }
        let s = s138(self);
        if s & 0x2000 != 0 {
            if s & 0x80_0000 != 0 {
                self.ram.w32(g, if s & 3 == 2 { 0x51 } else { 0x50 });
            } else {
                match s138(self) & 0xc {
                    4 => self.ram.w32(g, 0x84),
                    8 => self.ram.w32(g, 0x85),
                    _ => {}
                }
                match s138(self) & 3 {
                    1 => self.ram.w32(g, 0x88),
                    2 => self.ram.w32(g, 0x89),
                    _ => {}
                }
            }
        }
        let s = s138(self);
        if s & 0x4000 != 0 {
            if s & 0x80_0000 != 0 {
                self.ram.w32(g, 0x5b);
            } else {
                self.ram.w32(g, if s138(self) & 3 == 2 { 0x82 } else { 0x80 });
            }
        }
        let s = s138(self);
        if s & 0x8000 != 0 {
            match s & 0xc {
                4 => self.ram.w32(g, 0x5f),
                8 => self.ram.w32(g, 0x5e),
                _ => {}
            }
            if self.ram.r32(f + 0x12c) & 0x10_0000 != 0 {
                self.ram.w32(g, 0x53);
            }
        }
        let s = s138(self);
        if s & 0x1_0000 != 0 {
            if s & 0x80_0000 != 0 {
                match s & 0xc {
                    4 => self.ram.w32(g, 0x55),
                    8 => self.ram.w32(g, 0x56),
                    _ => {}
                }
                if s138(self) & 3 == 1 {
                    self.ram.w32(g, 0x60);
                }
            } else {
                match s138(self) & 0xc {
                    4 => self.ram.w32(g, 0x87),
                    8 => self.ram.w32(g, 0x86),
                    _ => {}
                }
                match s138(self) & 3 {
                    1 => self.ram.w32(g, 0x8c),
                    2 => self.ram.w32(g, 0x8d),
                    _ => {}
                }
            }
        }
        let s = s138(self);
        if s & 0x4_0000 != 0 {
            if s & 0x80_0000 != 0 {
                self.ram.w32(g, if s & 3 == 2 { 0x57 } else { 0x54 });
            } else {
                self.ram.w32(g, if s138(self) & 3 == 2 { 0x83 } else { 0x81 });
            }
        }
        self.ram.r32(g)
    }

    /// 0x134944: the pending move (+0x13c 0x80000) taken: in the 0x3000 state the guard (0x133fcc) first, else
    /// +0x230; -2 without one.
    pub(crate) fn f_134944(&mut self, a0: u32) -> u32 {
        let f = a0;
        let w = self.ram.r32(f + 0x13c);
        if w & 0x8_0000 == 0 {
            return 0xffff_fffe;
        }
        self.ram.w32(f + 0x13c, w & 0xfff7_ffff);
        if self.ram.r32(f + 0x128) & 0x3000 != 0x3000 {
            return self.ram.r32(f + 0x230);
        }
        let v = self.ram.r32(f + 0x12c) | 0x4000;
        self.ram.w32(f + 0x12c, v);
        let r = self.f_133fcc(f);
        if (r as i32) >= 0 {
            r
        } else {
            self.ram.r32(f + 0x230)
        }
    }

    /// 0x1349c4: the fighter's move while hit or guarding (+0x128 0x200, or +0x12c 0x2000000 the stagger): the
    /// guard kept (0x24) or ended, the stagger moves 0x30..0x38, the get-up (1 / 0xb), or -1 / -2 / 3 / 0xb from the
    /// timers and the input; the result also in 0x20df50 where the program puts it.
    ///
    /// Signature: the result (v0) added (the generated stub had none; its caller 0x1364fc uses it).
    pub(crate) fn f_1349c4(&mut self, a0: u32) -> u32 {
        let f = a0;
        let g = GP_5FA0;
        let st = self.ram.r32(f + 0x128);
        if (st as i32) < 0 {
            let v = (self.ram.r32(f + 0x12c) & 0xfdff_fffb) | 1;
            self.ram.w32(f + 0x12c, v);
            return 0xffff_fffe;
        }
        if self.ram.r32(f + 0x12c) & 0x200_0000 != 0 {
            self.ram.w32(f + 0x220, 0x30);
            self.ram.w32(f + 0x224, 0xffff_ffff);
            self.ram.w32(f + 0x2a0, 0);
            let m = if st & 0x800 != 0 {
                if self.ram.rf32(f + 0x1c4) == 0.0 {
                    self.ram.w32(f + 0x1c4, 0x3efa_0000);
                }
                if self.ram.r32(f + 0x12c) & 4 != 0 {
                    0x34
                } else {
                    0x33
                }
            } else if self.ram.r32(f + 0x12c) & 4 != 0 {
                if self.ram.r32(f + 0x128) & 0x10 != 0 {
                    0x38
                } else if self.ram.r32(f + 0x138) & 0x40_0000 != 0 {
                    0x36
                } else {
                    0x37
                }
            } else if self.ram.r32(f + 0x128) & 0x10 != 0 {
                0x32
            } else if self.ram.r32(f + 0x138) & 0x40_0000 != 0 {
                0x30
            } else {
                0x31
            };
            self.ram.w32(g, m);
        } else if self.ram.r32(f + 0x128) & 0x200 != 0 {
            let rate = |m: &Machine, at: u32| (m.ram.ri16(at) as i32).wrapping_mul(m.ram.ri32(f + 0x21c));
            let mut to_c34 = false;
            let mut at_bb0 = false;
            if self.ram.ri32(f + 0x23c) < self.ram.ri32(f + 0x21c) << 2 {
                at_bb0 = true;
            } else {
                if self.ram.ri32(f + 0x2b8) > 0 {
                    if (self.f_133df0(f) as i32) >= 0 {
                        let v = self.ram.r32(f + 0x13c) | 0x20;
                        self.ram.w32(f + 0x13c, v);
                    }
                }
                let opp = self.ram.r32(f + 0x24);
                if self.ram.r32(opp + 0x13c) & 0x800 == 0 {
                    to_c34 = true;
                } else {
                    let w = self.ram.r32(f + 0x13c);
                    if w & 0x20 != 0 && self.ram.r32(opp + 0x280) != 0 {
                        self.ram.w32(f + 0x13c, w & 0xffff_ffdf);
                        if self.ram.ri32(opp + 0x144) >= 0 {
                            self.ram.w32(opp + 0x144, 0xffff_ffff);
                        }
                        if self.ram.r16(f + 0x12) & 0xf == 0 {
                            let v = self.ram.r32(f + 0x268).wrapping_add(0x168);
                            self.ram.w32(f + 0x268, v);
                        }
                        self.ram.w32(f + 0x224, 0xffff_ffff);
                        self.ram.w32(g, 0x24);
                        return 0x24;
                    }
                    at_bb0 = true;
                }
            }
            if at_bb0 && !to_c34 {
                let opp = self.ram.r32(f + 0x24);
                if self.ram.r32(opp + 0x13c) & 0x800 != 0 {
                    let v = self.ram.ri32(f + 0x2b8);
                    if self.ram.ri32(f + 0x23c) < rate(self, 0x001f_4baa) && v > 0 {
                        if self.ram.r32(opp + 0x280) != 0 {
                            let w = self.ram.r32(f + 0x13c) & 0xffff_ffdf;
                            self.ram.w32(f + 0x13c, w);
                            if self.ram.ri32(opp + 0x144) >= 0 {
                                self.ram.w32(opp + 0x144, 0xffff_ffff);
                            }
                            self.ram.w32(f + 0x224, 0xffff_ffff);
                            self.ram.w32(g, 0x24);
                            return 0x24;
                        }
                        let v = self.ram.ri32(f + 0x2b8);
                        self.ram.wi32(f + 0x2b8, v.wrapping_add(1));
                    } else {
                        self.ram.wi32(f + 0x2b8, v.wrapping_add(1));
                    }
                }
            }
            if self.ram.ri32(f + 0x23c) >= rate(self, 0x001f_4baa) {
                self.ram.w32(f + 0x148, 0);
            }
            if self.ram.ri32(f + 0x23c) < rate(self, 0x001f_4bac) {
                return 0xffff_ffff;
            }
            if self.ram.r32(f + 0x128) & 0x800 != 0 {
                return 0xffff_fffe;
            }
            self.f_133f2c(f);
            if self.ram.r32(GP_5F98) & 0x4000 != 0 {
                return 0xb;
            }
            if self.ram.r32(GP_5F98) & 0x8000 != 0 {
                return 3;
            }
            return 0xffff_fffe;
        }
        // 0x134cb0
        let v = self.ram.r32(f + 0x12c) & 0xfdff_fffb;
        self.ram.w32(f + 0x12c, v);
        if self.ram.r32(f + 0x818) & 0x20 != 0 && self.ram.r32(f + 0x23c) == self.ram.r32(f + 0x21c).wrapping_mul(5) {
            let m = if self.ram.r32(f + 0x128) & 0x10 != 0 { 0xb } else { 1 };
            self.ram.w32(g, m);
            return m;
        }
        let v = self.ram.r32(f + 0x2a0).wrapping_add(self.ram.r32(f + 0x21c));
        self.ram.w32(f + 0x2a0, v);
        let m = self.ram.r32(f + 0x220);
        if m == 0x35 || m == 0x3f {
            if self.ram.r32(f + 0x130) & 0x400_0000 == 0 {
                return 0xffff_fffe;
            }
            let v = self.ram.r32(f + 0x12c) | 1;
            self.ram.w32(f + 0x12c, v);
            return self.ram.r32(g);
        }
        let r = self.f_133fcc(f);
        if (r as i32) >= 0 {
            self.ram.w32(g, r);
        }
        self.ram.r32(g)
    }

    /// 0x134da0: the fighter's move while crouching or down (+0x128 0x800): the stand-up and wake-up moves from its
    /// height over the floor (motion slots 0x11, 0x14, 3 against +0x15c), the down timer +0x2a0 and the input; the
    /// result also in 0x20df50 where the program puts it.
    ///
    /// Signature: the result (v0) added (the generated stub had none; its caller 0x1364fc uses it).
    pub(crate) fn f_134da0(&mut self, a0: u32) -> u32 {
        let f = a0;
        let g = GP_5FA0;
        if self.ram.r32(f + 0x128) & 0x800 == 0 {
            return self.ram.r32(g);
        }
        // a motion slot's height (+0x34 of its matrix) as a double against the floor (+0x15c) less k: -1 / 0 / 1
        let cmp = |m: &mut Machine, slot: u32, k: f64| -> i32 {
            let obj = m.ram.r32(f + 0x110);
            let i = m.f_16e40c(obj, slot);
            let obj = m.ram.r32(f + 0x110);
            let at = (i << 6).wrapping_add(m.ram.r32(obj + 0x1c));
            let a = m.ram.rf32(at + 0x34) as f64;
            let b = m.ram.rf32(f + 0x15c) as f64 - k;
            if a < b {
                -1
            } else if a > b {
                1
            } else {
                0
            }
        };
        // the lying-down move: 0x8a, else 0x61 / 0x62 by +0x1c8
        let lying = |m: &mut Machine| -> u32 {
            let v = if cmp(m, 3, 100.0) >= 0 {
                0x8a
            } else if m.ram.r32(f + 0x1c8) == 0x800 {
                0x61
            } else {
                0x62
            };
            m.ram.w32(g, v);
            v
        };
        if 5.0 < self.ram.rf32(f + 0x1c0) {
            let up = cmp(self, 0x11, 40.0) > 0 || cmp(self, 0x14, 40.0) > 0;
            if up {
                if self.ram.r32(f + 0x128) & 0x400_0000 != 0 {
                    let v = self.ram.r32(f + 0x230);
                    self.ram.w32(g, v);
                    return v;
                }
                if self.ram.r32(f + 0x220) != 0x5a {
                    self.ram.w32(g, 0x5a);
                    return 0x5a;
                }
            }
        }
        let t = self.ram.ri32(f + 0x2a0);
        if t > 0 {
            let v = t.wrapping_sub(self.ram.ri32(f + 0x21c));
            self.ram.wi32(f + 0x2a0, v);
            if v < 0 {
                self.ram.w32(f + 0x2a0, 0);
            }
        }
        let w = self.ram.r32(f + 0x12c);
        if (w as i32) < 0 {
            if w & 0x100_0000 == 0 {
                return 0xffff_fffe;
            }
            lying(self);
            return self.ram.r32(g);
        }
        if self.ram.r32(f + 0x128) & 0x400_0000 != 0 {
            if self.ram.r32(f + 0x12c) & 0x100_0000 != 0 && self.ram.r32(f) & 0x4010 != 0x4010 {
                lying(self);
                return self.ram.r32(g);
            }
        } else {
            let mut lie = true;
            if self.ram.rf32(f + 0x1d8) == 0.0 {
                let x = self.ram.rf32(f + 0x1cc);
                let x = if x < 0.0 { -x } else { x };
                if (x as f64) < 3.125 {
                    lie = false;
                }
            }
            if lie && self.ram.r32(f + 0x12c) & 0x100_0000 != 0 {
                lying(self);
                return self.ram.r32(g);
            }
        }
        // 0x13510c: the get-up
        if self.ram.r32(GP_5F90) & 0xc0 != 0xc0 {
            return 0xffff_fffe;
        }
        if self.ram.r32(f + 0x2a0) != 0 {
            return 0xffff_fffe;
        }
        if self.ram.ri32(f + 0x298) > 0 {
            self.ram.w32(f + 0x298, 0);
        }
        let k = f64::from_bits(self.ram.r64(0x001f_e918));
        if cmp(self, 3, k) > 0 {
            self.ram.w32(g, 0x3e);
            self.ram.w32(f + 0x1dc, 0x3f70_0000);
            let x = self.ram.rf32(f + 0x1cc);
            let r = self.ram.rf32(f + 0x1d8);
            let v = if x < 0.0 { r - x } else { r + self.ram.rf32(f + 0x1cc) };
            self.ram.wf32(f + 0x1d8, v);
            self.ram.w32(f + 0x1cc, 0);
        } else {
            let d = self.ram.r32(GP_5F98);
            self.ram.w32(g, 0x3d);
            let v = if d & 0x1000 != 0 {
                0xc07a_0000
            } else if self.ram.r32(GP_5F98) & 0x4000 != 0 {
                0x3ffa_0000
            } else {
                0
            };
            self.ram.w32(f + 0x1c0, v);
            self.ram.w32(f + 0x1c4, 0x3efa_0000);
            let v = if self.ram.r32(GP_5F98) & 0x2000 != 0 {
                0x3fc8_0000
            } else if self.ram.r32(GP_5F98) & 0x8000 != 0 {
                0xbfc8_0000
            } else {
                0
            };
            self.ram.w32(f + 0x1cc, v);
        }
        self.ram.r32(g)
    }
}
