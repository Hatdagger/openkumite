//! The PS2 game's code ported by address (engine addition, `prog`): functions the second porting wave needed. Here
//! the CPU players' code their script op (2c, `ops_ai`) calls: the CPU player's random numbers (0x1399bc,
//! 0x139a10), its block's set up (0x161df4, 0x161e6c), its chances by skill (0x161f00), its decision step (0x162118,
//! 0x165b48), the pad recording / playback records (0x17c89c..0x17cfa4) and the file loads of its tables (0x11a3c0,
//! 0x119bf0, 0x11a304: by their effect, the engine's `files`, since there is no IOP).
//!
//! The CPU player's block (the script's `ctx + 0x14`): +0 flags, +4 its state (half), +6 a count, +8 a timer, +0xc
//! the fighter, +0x10 its random seed, +0x14 the pad buttons it presses (half), +0x16 frames (half), +0x18 / +0x1a
//! counts, +0x1c / +0x1e choices, +0x20 the chances forced (bits), +0x28..+0x54 its tables, +0x58 a pad record.
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return, clippy::if_same_then_else)]

use super::super::Machine;
use super::super::ram_map::POOL;

/// The pointer to the fight's settings (its +0x1c the CPU players' skill, 0..0x100).
const SETTINGS: u32 = 0x001f_54f4;
/// The halfword that stops the CPU players (non zero: they do nothing).
const AI_STOP: u32 = 0x001f_4058;
/// 400.0, 200.0, -50.0 as doubles (the program's inline constants).
const D400: u64 = 0x4079_0000_0000_0000;
const D200: u64 = 0x4069_0000_0000_0000;
const DM50: u64 = 0xc049_0000_0000_0000;

impl Machine {
    /// The CPU players' skill (the fight's settings +0x1c).
    fn ai_skill(&self) -> i32 {
        // (engine: a fighter's own skill, `cpu`)
        self.cpu_skill_of(self.ram.ri32(self.ram.r32(SETTINGS) + 0x1c))
    }

    /// The program's comparison of a float (as a double) with a double constant: -1, 0, 1.
    fn ai_cmpd(&mut self, x: f32, d: u64) -> i32 {
        let a = self.f_1ea918(x);
        self.f_1e9a78(a, d) as i32
    }

    /// The double the program keeps at `a`.
    fn ai_dbl(&self, a: u32) -> u64 {
        self.ram.r32(a) as u64 | (self.ram.r32(a + 4) as u64) << 32
    }

    /// The low byte of the CPU player's next random number (0x1399bc & 0xff).
    fn ai_rnd(&mut self, ai: u32) -> i32 {
        (self.f_1399bc(ai) & 0xff) as i32
    }

    /// "rand & 0xff < the chance `bit`": the chance (0x161f00) read first, then the random number.
    fn ai_chance(&mut self, ai: u32, bit: u32) -> bool {
        let s0 = self.f_161f00(ai, bit) as i32;
        self.ai_rnd(ai) < s0
    }

    /// 0x1399bc: the CPU player's next random number (a0 its block, the seed at +0x10: seed * 0x41c64e6d + 0x3039),
    /// 0..0x7fff.
    pub(crate) fn f_1399bc(&mut self, a0: u32) -> u32 {
        let v = self.ram.r32(a0 + 0x10).wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
        self.ram.w32(a0 + 0x10, v);
        let mut v1 = v as i32;
        if v1 < 0 {
            v1 = v1.wrapping_add(0xffff);
        }
        ((v1 >> 16) & 0x7fff) as u32
    }

    /// 0x139a10: the CPU player's next random number (as 0x1399bc) scaled into a1..a2: a1 + ((a2 - a1) * r) >> 15.
    pub(crate) fn f_139a10(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let r = self.f_1399bc(a0);
        a1.wrapping_add(a2.wrapping_sub(a1).wrapping_mul(r) >> 15)
    }

    /// 0x161df4: the CPU player's block a1 cleared for the script ctx a0: flags 0x1020, the fighter (ctx's owner
    /// +0x38) at +0xc, the rest 0.
    pub(crate) fn f_161df4(&mut self, a0: u32, a1: u32) {
        let f = self.ram.r32(self.ram.r32(a0 + 0x10) + 0x38);
        self.ram.w32(a1, 0x1020);
        self.ram.w16(a1 + 4, 0);
        self.ram.w16(a1 + 6, 0);
        self.ram.w32(a1 + 8, 0);
        self.ram.w32(a1 + 0xc, f);
        for o in (0x16..=0x26).step_by(2) {
            self.ram.w16(a1 + o, 0);
        }
        for o in (0x28..=0x54).step_by(4) {
            self.ram.w32(a1 + o, 0);
        }
        // (engine: the CPU's random seed +0x10, which the program leaves as the pool had it, drawn when the app
        // asks for randomness, `cpu`)
        self.cpu_seed_block(a1);
    }

    /// 0x161e6c: the CPU player's (block a1) tables set to the program's defaults (0x1f6728 its pad slots,
    /// 0x1f6648 its distances, 0x1f6658 its state counts, 0x1f6698.. its chances by skill, 16 bytes each).
    pub(crate) fn f_161e6c(&mut self, a0: u32, a1: u32) {
        let _ = a0;
        self.ram.w32(a1 + 0x28, 0x001f_6728);
        self.ram.w32(a1 + 0x2c, 0x001f_6648);
        self.ram.w32(a1 + 0x30, 0x001f_6658);
        for i in 0..9u32 {
            self.ram.w32(a1 + 0x34 + 4 * i, 0x001f_6698 + 0x10 * i);
        }
    }

    /// 0x161f00: the CPU player's (block a0) chance (0..0xff) for the decision a1 (one bit of 1..0x100): forced by
    /// its +0x20 bits (0xff when its flag 0x2000, else 0), else its table for a1 (+0x34.. by bit) at the skill / 16.
    pub(crate) fn f_161f00(&mut self, a0: u32, a1: u32) -> u32 {
        let table = match a1 {
            1 => 0x34,
            2 => 0x38,
            4 => 0x3c,
            8 => 0x40,
            0x10 => 0x44,
            0x20 => 0x48,
            0x40 => 0x4c,
            0x80 => 0x50,
            0x100 => 0x54,
            // the program gives whatever v1 held
            _ => return 0,
        };
        if self.ram.r16(a0 + 0x20) as u32 & a1 != 0 {
            return if self.ram.r32(a0) & 0x2000 != 0 { 0xff } else { 0 };
        }
        let i = (self.ai_skill() >> 4) as u32;
        self.ram.r8(self.ram.r32(a0 + table).wrapping_add(i)) as u32
    }

    /// 0x162118: the CPU player's decision step (script ctx a0, thread a1): from its state (+4: 0 start, 1 watch, 2
    /// guard, 3 attack, 4 approach, 5 act, 6 thrown / down, 7 a beast move, 8 rush) and both fighters' state, the pad
    /// buttons it presses (+0x14) and its next state; state 4 to 5 sets the thread's +8 to the move chosen.
    pub(crate) fn f_162118(&mut self, a0: u32, a1: u32) {
        let me = self.ram.r32(self.ram.r32(a0 + 0x10) + 0x38);
        self.cpu_fighter = me;
        let opp = self.ram.r32(me + 0x24);
        let ai = self.ram.r32(a0 + 0x14);
        if self.ram.ri16(AI_STOP) != 0 {
            return;
        }
        let r = |m: &Self, a: u32| m.ram.r32(a);
        let ri = |m: &Self, a: u32| m.ram.ri32(a);
        if r(self, me + 0x130) & 0x8001_8000 != 0 {
            self.ram.w16(ai + 0x16, 0);
            let v0 = r(self, ai);
            let v1 = v0 & 0xffff_ff7f;
            self.ram.w32(ai, v1);
            if v0 & 8 != 0 {
                self.ram.w32(ai, v1 | 0x10);
            }
            self.ram.w16(ai + 4, 0);
            self.ram.w16(ai + 0x14, 0);
            return;
        }
        let set = |m: &mut Self, a: u32, v: u32| m.ram.w32(a, v);
        let h = |m: &mut Self, o: u32, v: u32| m.ram.w16(ai + o, v as u16);
        // the buttons (s6)
        let mut s6: u32 = 0;
        // registers carried between blocks
        let mut s2: u32 = 0;
        let mut v0: u32 = 0;
        let st = self.ram.ri16(ai + 4) as i32 as u32;
        let mut l: u32 = match st {
            0 => 0x1621d4,
            1 => 0x162264,
            2 => 0x162760,
            3 => 0x162874,
            4 => 0x162e88,
            5 => 0x1630e4,
            6 => 0x1632dc,
            7 => 0x163474,
            8 => 0x163514,
            _ => 0x1635c8,
        };
        loop {
            match l {
                // state 0: the watch count from the state count table at the skill, then state 1
                0x1621d4 => {
                    let rv = self.f_1399bc(ai);
                    let p = r(self, ai + 0x30).wrapping_add(((self.ai_skill() >> 4) as u32).wrapping_mul(4));
                    let hi = self.ram.r16(p + 2) as i32;
                    let lo = self.ram.r16(p) as i32;
                    let mut v1 = (hi - lo + 1).wrapping_mul((rv & 0xff) as i32);
                    if v1 < 0 {
                        v1 += 0xff;
                    }
                    let v1 = (v1 >> 8).wrapping_add(self.ram.r16(p) as i32) as u32;
                    h(self, 0x18, v1);
                    h(self, 0x1a, (((v1 << 16) as i32) >> 17) as u32);
                    let w = r(self, ai);
                    set(self, ai, (w & 0xffff_fefd) | 1);
                    h(self, 0x1c, 0xffff);
                    h(self, 4, 1);
                    l = 0x162264;
                }
                // state 1
                0x162264 => {
                    s2 = r(self, me + 0x128);
                    if s2 & 0xc000_0000 != 0 {
                        l = 0x1635c8;
                    } else if s2 & 0x1000_0200 == 0x1000_0000 {
                        let mut go3 = false;
                        if ri(self, opp + 0x128) < 0 {
                            let v1 = ri(self, opp + 0x274);
                            if !(ri(self, opp + 0x21c).wrapping_mul(5) < v1) && v1 >= 0 {
                                go3 = self.ai_chance(ai, 1);
                            }
                        }
                        if go3 {
                            v0 = 3;
                            l = 0x162858;
                        } else {
                            if r(self, me + 0x128) & 0x10 != 0 {
                                s6 = 0x4000;
                            }
                            l = 0x1635c8;
                        }
                    } else if s2 & 0x8000 != 0 {
                        h(self, 6, 0);
                        let a0w = r(self, ai);
                        set(self, ai, a0w & 0xffff_ffbf);
                        let mut s3 = false;
                        if r(self, opp + 0x128) & 0x2000_0000 == 0 && ri(self, me + 0x2b0) > 0 {
                            if a0w & 0x80 == 0 {
                                s3 = true;
                            } else {
                                let s0 = if r(self, opp + 0x220) == 0x186 { (self.f_161f00(ai, 0x80) as i32) / 2 } else { self.f_161f00(ai, 0x80) as i32 };
                                if self.ai_rnd(ai) < s0 {
                                    s3 = true;
                                }
                            }
                        }
                        if s2 & 0x10_0000 != 0 && r(self, me + 0x13c) & 0x10 != 0 && self.ai_chance(ai, 0x80) {
                            s6 = 0xc0;
                            l = 0x1635c8;
                            continue;
                        }
                        if !s3 {
                            h(self, 0x1c, 0);
                            l = 0x162dd0;
                            continue;
                        }
                        let v1 = r(self, ai);
                        if v1 & 0x8000 != 0 {
                            h(self, 0x1c, 0);
                            l = 0x162dd0;
                            continue;
                        }
                        let v1 = v1 | 0x80;
                        set(self, ai, v1);
                        if v1 & 0x30000 != 0x30000 {
                            set(self, ai, v1 | 0x30000);
                            s6 = 0xc0;
                            l = 0x1635c8;
                        } else {
                            let w = r(self, ai);
                            set(self, ai, w & 0xfffc_ffff);
                            h(self, 0x1c, 0);
                            l = 0x162dd0;
                        }
                    } else {
                        l = 0x162434;
                    }
                }
                0x162434 => {
                    let v1 = r(self, ai);
                    if v1 & 0x8000 != 0 {
                        set(self, ai, v1 & 0xffff_7fff);
                    }
                    if s2 & 0x800 == 0 || r(self, me + 0x12c) & 0x4_0000 == 0 {
                        v0 = r(self, me + 0x12c);
                        l = 0x1625c0;
                        continue;
                    }
                    if ri(self, opp + 0x128) < 0 && ri(self, opp + 0x278) <= 0 && self.ai_chance(ai, 2) {
                        v0 = 3;
                        l = 0x162858;
                        continue;
                    }
                    s6 = if r(self, me + 0x124) & 1 != 0 { 0x10 } else { 0x8010 };
                    let d = self.ai_dbl(0x0020_1608);
                    let x = self.ram.rf32(me + 0x1ac);
                    if self.ai_cmpd(x, d) <= 0 {
                        l = 0x1635c8;
                        continue;
                    }
                    let x = self.ram.rf32(me + 0x1ac);
                    if self.ai_cmpd(x, DM50) >= 0 {
                        l = 0x1635c8;
                        continue;
                    }
                    let x = self.ram.rf32(me + 0x1a8);
                    if self.ai_cmpd(x, D200) >= 0 {
                        l = 0x1635c8;
                        continue;
                    }
                    if !self.ai_chance(ai, 0x100) {
                        l = 0x1635c8;
                        continue;
                    }
                    let i = if self.ram.ri16(me + 0x12) != 0 { self.f_1399bc(ai) & 7 } else { self.f_1399bc(ai) & 3 };
                    s6 = self.ram.r16(0x001f_65d0 + i * 2) as u32;
                    if r(self, me + 0x12c) & 0x40_0000 != 0 && s6 & 0x2000 != 0 {
                        s6 = (s6 & 0xffff_dfff) | 0x8000;
                    }
                    l = 0x1635c8;
                }
                0x1625c0 => {
                    if v0 & 0x200_0000 != 0 {
                        let c = self.ram.r16(ai + 6) as u32;
                        h(self, 6, c.wrapping_add(1));
                    }
                    let s3 = ri(self, me + 0x1a0).wrapping_abs();
                    if s3 >= 0x6001 {
                        h(self, 0x1c, 1);
                        l = 0x162dd0;
                        continue;
                    }
                    if s3 >= 0x2001 {
                        h(self, 0x1c, 2);
                        l = 0x162dd0;
                        continue;
                    }
                    if self.ram.ri16(ai + 0x18) == 0 {
                        h(self, 0x1c, 3);
                        l = 0x162dd0;
                        continue;
                    }
                    let nv = (self.ram.r16(ai + 0x18) as u32).wrapping_sub(1);
                    h(self, 0x18, nv);
                    if ((nv << 16) as i32) <= 0 {
                        h(self, 0x1c, 3);
                        l = 0x162dd0;
                        continue;
                    }
                    s2 = r(self, opp + 0x128);
                    if (s2 as i32) >= 0 {
                        l = 0x16270c;
                        continue;
                    }
                    let x = self.ram.rf32(me + 0x1a8);
                    if self.ai_cmpd(x, D400) >= 0 {
                        l = 0x16270c;
                        continue;
                    }
                    if r(self, opp + 0x134) & 2 != 0 || ri(self, opp + 0x278) > 0 {
                        h(self, 0x1c, 5);
                        l = 0x162dd0;
                        continue;
                    }
                    if !self.ai_chance(ai, 1) {
                        v0 = 2;
                        l = 0x16275c;
                        continue;
                    }
                    if !self.ai_chance(ai, 2) {
                        v0 = 4;
                        l = 0x16335c;
                        continue;
                    }
                    // the opponent's (+0x12c & 0x400) without (+0x128 & 0x80000)
                    let w = r(self, opp + 0x128) & 0x8_0000 | (r(self, opp + 0x12c) & 0x400);
                    if w != 0x400 {
                        v0 = 3;
                        l = 0x162858;
                    } else {
                        v0 = 4;
                        l = 0x16335c;
                    }
                }
                // the opponent's state matched against the table at 0x1f65e0 (entries 6..0x18)
                0x16270c => {
                    let mut s3 = 6u32;
                    let mut hit = false;
                    while s3 < 0x19 {
                        let v1 = r(self, 0x001f_65e0 + s3 * 4);
                        if s2 & v1 == v1 {
                            h(self, 0x1c, s3);
                            hit = true;
                            break;
                        }
                        s3 += 1;
                    }
                    if hit {
                        l = 0x162d9c;
                        continue;
                    }
                    if r(self, me + 0x128) & 0x10 != 0 {
                        s6 = 0x4000;
                    }
                    h(self, 0x1c, 0xffff);
                    l = 0x1635c8;
                }
                0x16275c => {
                    h(self, 4, v0);
                    l = 0x162760;
                }
                // state 2
                0x162760 => {
                    if r(self, opp + 0x128) & 0x8000 != 0 {
                        h(self, 4, 0);
                        l = 0x1635c8;
                        continue;
                    }
                    if r(self, opp + 0x270) == 0 {
                        l = 0x1635c4;
                        continue;
                    }
                    if r(self, me + 0x12c) & 0x4_0000 != 0 {
                        let w = r(self, ai);
                        set(self, ai, w & 0xffff_fffe);
                        l = 0x1635c8;
                        continue;
                    }
                    let w = r(self, ai);
                    set(self, ai, w & 0xffff_fffe);
                    let x = self.ram.rf32(me + 0x1a8);
                    if self.ai_cmpd(x, D400) >= 0 {
                        l = 0x1635c8;
                        continue;
                    }
                    if r(self, opp + 0x134) & 0x80 == 0 || r(self, opp + 0x12c) & 0x4_0000 != 0 {
                        l = 0x1635c8;
                        continue;
                    }
                    if r(self, me + 0x128) & 0x10 != 0 {
                        s6 = 0x4000;
                        l = 0x1635c8;
                        continue;
                    }
                    let v1 = ri(self, opp + 0x21c);
                    let a0v = ri(self, opp + 0x274);
                    if !(a0v < v1.wrapping_mul(0xe)) || !(v1.wrapping_mul(5) < a0v) {
                        l = 0x1635c8;
                        continue;
                    }
                    if self.ai_rnd(ai) <= 0xf {
                        s6 = 0x4000;
                    }
                    l = 0x1635c8;
                }
                0x162858 => {
                    h(self, 4, v0);
                    let w = r(self, ai);
                    set(self, ai, w & 0xffff_fbff);
                    h(self, 0x18, 0);
                    l = 0x162874;
                }
                // state 3
                0x162874 => {
                    if r(self, me + 0x12c) & 0x200_0000 != 0 {
                        let c = self.ram.r16(ai + 6) as u32;
                        h(self, 6, c.wrapping_add(1));
                        s6 = if r(self, ai) & 0x400 != 0 { 0x4000 } else { 0 };
                        h(self, 0x18, 0);
                        l = 0x162c68;
                        continue;
                    }
                    if r(self, me + 0x12c) & 0x4000_0000 == 0 {
                        l = 0x162a30;
                        continue;
                    }
                    let mut via940 = false;
                    if r(self, me + 0x128) & 0x200 != 0 && !((ri(self, opp + 0x21c) << 1) < ri(self, opp + 0x274)) {
                        let d = self.ai_dbl(0x0020_1610);
                        let x = self.ram.rf32(me + 0x1a8);
                        if self.ai_cmpd(x, d) < 0 {
                            if ri(self, opp + 0x274) > 0 {
                                via940 = true;
                            } else if ri(self, opp + 0x278) < 0 && (ri(self, opp + 0x21c) << 2) as u32 & r(self, opp + 0x26c) == 0 {
                                via940 = true;
                            }
                        }
                    }
                    if via940 {
                        let a1v = if r(self, me + 0x12c) & 0x80 != 0 { 0x20 } else { 0x10 };
                        if self.ai_chance(ai, a1v) && r(self, opp + 0x280) != 0 {
                            s6 = 0x2010;
                        }
                    }
                    if r(self, opp + 0x134) & 0x2_0000 != 0 {
                        let x = self.ram.rf32(me + 0x1a8);
                        if self.ai_cmpd(x, D400) < 0 && self.ai_chance(ai, 4) && !((ri(self, opp + 0x21c) << 1) < ri(self, opp + 0x274)) {
                            s6 |= if r(self, me + 0x124) & 1 != 0 { 0x10 } else { 0x8010 };
                        }
                    }
                    if s6 != 0 {
                        l = 0x162c68;
                    } else {
                        s6 = if r(self, ai) & 0x400 != 0 { 0x4000 } else { 0 };
                        l = 0x162c68;
                    }
                }
                0x162a30 => {
                    let mut call: Option<u32> = None;
                    if !((ri(self, opp + 0x21c) << 1) < ri(self, opp + 0x274)) {
                        let d = self.ai_dbl(0x0020_1618);
                        let x = self.ram.rf32(me + 0x1a8);
                        if self.ai_cmpd(x, d) < 0 {
                            if r(self, me + 0x12c) & 0x80 != 0 {
                                call = Some(0x20);
                            } else if r(self, ai) & 0x400 == 0 || r(self, opp + 0x134) & 0xc0 != 0 {
                                call = Some(0x10);
                            }
                        }
                    }
                    if let Some(a1v) = call {
                        if self.ai_chance(ai, a1v) && r(self, opp + 0x280) != 0 {
                            s6 = 0x2010;
                        }
                    }
                    if r(self, ai) & 0x400 != 0 {
                        s6 |= 0x4000;
                        l = 0x162ba8;
                        continue;
                    }
                    let x = self.ram.rf32(me + 0x1a8);
                    if self.ai_cmpd(x, D400) >= 0 {
                        l = 0x162ba8;
                        continue;
                    }
                    let v1 = r(self, opp + 0x134);
                    if v1 & 0x80 != 0 || r(self, me + 0x128) & 0x10 != 0 {
                        l = 0x162ba8;
                        continue;
                    }
                    let c = if v1 & 0x40 != 0 {
                        ri(self, opp + 0x274) < ri(self, opp + 0x21c).wrapping_mul(10)
                    } else {
                        if !(ri(self, opp + 0x21c).wrapping_mul(5) < ri(self, opp + 0x274)) {
                            l = 0x162ba8;
                            continue;
                        }
                        let s0 = self.ai_skill() / 12;
                        self.ai_rnd(ai) < s0
                    };
                    if c {
                        let w = r(self, ai);
                        set(self, ai, w | 0x400);
                        s6 = 0x4008;
                    }
                    l = 0x162ba8;
                }
                0x162ba8 => {
                    if r(self, ai) & 0x100 != 0 {
                        l = 0x162bb8;
                        continue;
                    }
                    if r(self, opp + 0x134) & 0x2_0000 == 0 {
                        l = 0x162c68;
                        continue;
                    }
                    let x = self.ram.rf32(me + 0x1a8);
                    if self.ai_cmpd(x, D400) >= 0 || ri(self, opp + 0x274) < ri(self, opp + 0x21c) {
                        l = 0x162c68;
                        continue;
                    }
                    if !self.ai_chance(ai, 4) {
                        l = 0x162c68;
                        continue;
                    }
                    let w = r(self, ai);
                    set(self, ai, w | 0x100);
                    l = 0x162bb8;
                }
                0x162bb8 => {
                    if !((ri(self, opp + 0x21c) << 1) < ri(self, opp + 0x274)) {
                        s6 |= if r(self, me + 0x124) & 1 != 0 { 0x10 } else { 0x8010 };
                    }
                    l = 0x162c68;
                }
                0x162c68 => {
                    let v1 = r(self, ai);
                    if v1 & 0x20 != 0 {
                        if v1 & 0x40 != 0 {
                            let s0 = (self.ram.ri16(ai + 6) as i32 - 5) * 3;
                            if self.ai_rnd(ai) < s0 {
                                v0 = 2;
                                l = 0x16275c;
                                continue;
                            }
                        } else if !(self.ram.ri16(ai + 6) < 6) {
                            let w = r(self, ai);
                            set(self, ai, w | 0x40);
                        }
                    }
                    if r(self, me + 0x12c) & 0x400 != 0 || r(self, me + 0x128) & 0x8000 != 0 {
                        h(self, 4, 0);
                        l = 0x1635c8;
                        continue;
                    }
                    let x = self.ram.rf32(me + 0x1a8);
                    if self.ai_cmpd(x, D400) > 0 || r(self, opp + 0x134) & 2 != 0 {
                        h(self, 4, 0);
                        l = 0x1635c8;
                        continue;
                    }
                    if r(self, opp + 0x12c) & 0x400 != 0 && r(self, opp + 0x128) & 0x8008_0000 == 0 {
                        h(self, 4, 0);
                        l = 0x1635c8;
                        continue;
                    }
                    if ri(self, opp + 0x128) >= 0 {
                        h(self, 4, 0);
                        l = 0x1635c8;
                        continue;
                    }
                    if r(self, ai) & 0x1000 != 0 {
                        if r(self, opp + 0x270) != 0 || ri(self, opp + 0x278) < 0 {
                            l = 0x1635c8;
                        } else {
                            h(self, 4, 0);
                            l = 0x1635c8;
                        }
                    } else {
                        if r(self, opp + 0x270) != 0 {
                            l = 0x1635c8;
                        } else if s6 & 0x4000 == 0 {
                            h(self, 4, 0);
                            l = 0x1635c8;
                        } else if ri(self, opp + 0x278) < 0 {
                            l = 0x1635c8;
                        } else {
                            h(self, 4, 0);
                            l = 0x1635c8;
                        }
                    }
                }
                0x162d9c => {
                    if self.ram.ri16(ai + 0x1a) < self.ram.ri16(ai + 0x18) {
                        if r(self, me + 0x128) & 0x10 != 0 {
                            s6 = 0x4000;
                        }
                        h(self, 0x1c, 0xffff);
                        h(self, 4, 1);
                        l = 0x1635c8;
                    } else {
                        l = 0x162dd0;
                    }
                }
                // the move chosen: the distance band (+0x1e) by the distance table, a count by the skill, state 4
                0x162dd0 => {
                    if self.ram.ri16(ai + 0x1c) == -1 {
                        h(self, 4, 0);
                    }
                    let mut i = 0u32;
                    loop {
                        let t = self.ram.rf32(r(self, ai + 0x2c).wrapping_add(i * 4));
                        if self.ram.rf32(me + 0x1a8) < t {
                            break;
                        }
                        i += 1;
                        if i >= 3 {
                            break;
                        }
                    }
                    h(self, 0x1e, i);
                    let k = 0x100 - self.ai_skill();
                    let s3 = self.ai_rnd(ai) + self.ai_rnd(ai);
                    let mut v = k.wrapping_mul(s3);
                    if v < 0 {
                        v += 0x1fff;
                    }
                    h(self, 0x18, (v >> 13) as u32);
                    let w = r(self, ai);
                    set(self, ai, w & 0xffff_fefd);
                    h(self, 4, 4);
                    l = 0x162e88;
                }
                // state 4
                0x162e88 => {
                    let ok = r(self, opp + 0x134) & 2 == 0 && ri(self, opp + 0x128) < 0 && r(self, me + 0x12c) & 0x400 == 0 && ri(self, opp + 0x278) <= 0;
                    if !ok {
                        l = 0x162ffc;
                        continue;
                    }
                    let w = r(self, ai) | 1;
                    set(self, ai, w);
                    if w & 2 == 0 {
                        if !self.ai_chance(ai, 1) {
                            let w = r(self, ai);
                            set(self, ai, w & 0xffff_fffe);
                            l = 0x162fe8;
                        } else {
                            let t = self.ram.rf32(r(self, ai + 0x2c) + 4);
                            if self.ram.rf32(me + 0x1a8) < t {
                                let w = r(self, ai);
                                set(self, ai, w | 2);
                            }
                            l = 0x162fe8;
                        }
                        continue;
                    }
                    if r(self, me + 0x128) & 0x10 == 0 && r(self, opp + 0x134) & 0xc0 == 0x40 {
                        s6 = 0x4008;
                    }
                    if r(self, ai) & 0x100 != 0 {
                        l = 0x162f18;
                        continue;
                    }
                    if r(self, opp + 0x134) & 0x2_0000 == 0 || ri(self, opp + 0x274) < ri(self, opp + 0x21c) {
                        l = 0x162fe8;
                        continue;
                    }
                    if !self.ai_chance(ai, 4) {
                        l = 0x162fe8;
                        continue;
                    }
                    let w = r(self, ai);
                    set(self, ai, w | 0x100);
                    l = 0x162f18;
                }
                0x162f18 => {
                    s6 |= if r(self, me + 0x124) & 1 != 0 { 0x10 } else { 0x8010 };
                    l = 0x162fe8;
                }
                0x162fe8 => {
                    if r(self, me + 0x128) & 0x10 != 0 {
                        s6 |= 0x4000;
                    }
                    l = 0x162ffc;
                }
                0x162ffc => {
                    if r(self, me + 0x12c) & 0x200_0000 != 0 {
                        let c = self.ram.r16(ai + 6) as u32;
                        h(self, 6, c.wrapping_add(1));
                    }
                    let v1 = r(self, me + 0x128);
                    if v1 & 0x8000 != 0 {
                        if v1 & 0x30000 != 0 {
                            h(self, 6, 0);
                            l = 0x163290;
                            continue;
                        }
                        if v1 & 0x10_0000 != 0 && r(self, opp + 0x128) & 0x4000_0000 != 0 {
                            h(self, 4, 0);
                            l = 0x1635c8;
                            continue;
                        }
                        if ri(self, me + 0x2ac) > 0 {
                            v0 = 7;
                            l = 0x163300;
                            continue;
                        }
                    }
                    if r(self, me + 0x12c) & 0x2000_0000 != 0 && r(self, me + 0x128) & 0x8000 == 0 {
                        h(self, 4, 0);
                        l = 0x1635c8;
                        continue;
                    }
                    if self.ram.ri16(ai + 0x18) != 0 {
                        let c = self.ram.r16(ai + 0x18) as u32;
                        h(self, 0x18, c.wrapping_sub(1));
                        l = 0x1635c8;
                        continue;
                    }
                    if r(self, ai) & 0x200 != 0 {
                        h(self, 4, 0);
                        l = 0x1635c8;
                        continue;
                    }
                    let mv = ((self.ram.ri16(ai + 0x1c) as i32) << 2).wrapping_add(self.ram.ri16(ai + 0x1e) as i32);
                    self.ram.wi32(a1 + 8, mv);
                    let w = r(self, ai);
                    set(self, ai, (w & 0xffff_fef5) | 0x10);
                    h(self, 4, 5);
                    l = 0x1635c8;
                }
                // state 5
                0x1630e4 => {
                    if r(self, r(self, a0 + 0x10) + 0x118) == 0 {
                        h(self, 4, 0);
                    }
                    if ri(self, opp + 0x128) < 0
                        && r(self, me + 0x12c) & 0x400 == 0
                        && r(self, opp + 0x12c) & 0x400 == 0
                        && ri(self, opp + 0x278) <= 0
                        && self.ai_chance(ai, 1)
                        && self.ram.ri16(ai + 0x1c) == 3
                        && r(self, me + 0x128) & 0x1000_0000 == 0
                    {
                        let t = self.ram.rf32(r(self, ai + 0x2c) + 4);
                        if self.ram.rf32(me + 0x1a8) < t && self.ai_chance(ai, 2) {
                            let w = r(self, ai);
                            set(self, ai, w | 0x10);
                            v0 = 3;
                            l = 0x162858;
                            continue;
                        }
                    }
                    if r(self, me + 0x12c) & 0x200_0000 != 0 {
                        let c = self.ram.r16(ai + 6) as u32;
                        h(self, 6, c.wrapping_add(1));
                    }
                    let v1 = r(self, me + 0x128);
                    if v1 & 0x8000 != 0 {
                        if v1 & 0x30000 != 0 {
                            let w = r(self, ai);
                            set(self, ai, w | 0x10);
                            h(self, 6, 0);
                            l = 0x163290;
                            continue;
                        }
                        if r(self, me + 0x128) & 0x10_0000 != 0 && r(self, opp + 0x128) & 0x4000_0000 != 0 {
                            let w = r(self, ai);
                            set(self, ai, w | 0x10);
                            l = 0x1635c4;
                            continue;
                        }
                        if ri(self, me + 0x2ac) > 0 {
                            let w = r(self, ai);
                            set(self, ai, w | 0x10);
                            v0 = 7;
                            l = 0x163300;
                            continue;
                        }
                    }
                    if r(self, me + 0x12c) & 0x2000_0000 != 0 && r(self, me + 0x128) & 0x8000 == 0 {
                        let w = r(self, ai);
                        set(self, ai, w | 0x10);
                        l = 0x1635c4;
                    } else {
                        l = 0x1635c8;
                    }
                }
                0x163290 => {
                    let w = r(self, ai);
                    set(self, ai, w & 0xffff_ffbf);
                    h(self, 4, 6);
                    let w = if self.ai_rnd(ai) < 0x20 { r(self, ai) | 4 } else { r(self, ai) & 0xffff_fffb };
                    set(self, ai, w);
                    l = 0x1632dc;
                }
                // state 6
                0x1632dc => {
                    if r(self, me + 0x128) & 0x200_0000 != 0 && r(self, me + 0x138) & 0x80_0000 != 0 {
                        v0 = 8;
                        l = 0x163300;
                        continue;
                    }
                    let v = r(self, me + 0x128);
                    if v & 0x30000 == 0 {
                        let x = self.ram.rf32(me + 0x1a8);
                        if self.ai_cmpd(x, D400) >= 0 {
                            h(self, 4, 0);
                            l = 0x1635c8;
                        } else if self.ai_rnd(ai) >= 0xc0 {
                            l = 0x1635c4;
                        } else {
                            v0 = 4;
                            l = 0x16335c;
                        }
                        continue;
                    }
                    if v & 0x4_0000 != 0 {
                        l = 0x1635c8;
                        continue;
                    }
                    let k = ri(self, me + 0x298);
                    if k < 0 {
                        l = 0x1635c8;
                        continue;
                    }
                    if k == 0 {
                        let s2r = self.ai_rnd(ai);
                        if s2r < 0x20 {
                            s6 = 0x2000;
                        } else if s2r < 0x40 {
                            s6 = 0x8000;
                        } else if s2r < 0x60 {
                            s6 = 0x1000;
                        } else if s2r <= 0x7f {
                            s6 = 0x4000;
                        }
                        l = 0x1635c8;
                        continue;
                    }
                    let s2r = self.ai_rnd(ai);
                    if r(self, ai) & 4 != 0 {
                        let x = self.ram.rf32(me + 0x1a8);
                        if self.ai_cmpd(x, D400) < 0 {
                            if s2r < (self.ai_skill() + 0x80) / 2 {
                                s6 = 0x40;
                            }
                            l = 0x1635c8;
                            continue;
                        }
                    }
                    if s2r < (self.ai_skill() + 0x20) / 2 {
                        s6 = if s2r & 1 != 0 { 0x8000 } else { 0x4000 };
                    }
                    l = 0x1635c8;
                }
                0x16335c => {
                    h(self, 0x1c, v0);
                    l = 0x162dd0;
                }
                0x163300 => {
                    h(self, 4, v0);
                    h(self, 0x18, 0);
                    l = 0x1635c8;
                }
                // state 7
                0x163474 => {
                    if ri(self, me + 0x2ac) == 0 || r(self, me + 0x128) & 0x8000 == 0 {
                        s6 = 0x18;
                        l = 0x1635c4;
                        continue;
                    }
                    let v1 = self.ram.ri16(ai + 0x18);
                    if v1 == 0 {
                        let s0 = self.f_161f00(ai, 0x40) as i32;
                        if s0 < self.ai_rnd(ai) {
                            l = 0x1635c8;
                            continue;
                        }
                        l = 0x1634d8;
                    } else if v1 == 1 {
                        l = 0x1634d8;
                    } else {
                        if self.ai_rnd(ai) < 0x40 {
                            h(self, 0x18, 1);
                        } else {
                            h(self, 0x18, 0);
                        }
                        l = 0x1635c8;
                    }
                }
                0x1634d8 => {
                    let w = r(self, ai);
                    s6 = if w & 0x4000 != 0 { 0x8010 } else { 0x4010 };
                    set(self, ai, w ^ 0x4000);
                    l = 0x1635c8;
                }
                // state 8
                0x163514 => {
                    if r(self, me + 0x128) & 0x200_0000 == 0 {
                        h(self, 4, 0);
                        l = 0x1635c8;
                        continue;
                    }
                    if r(self, me + 0x128) & 0x8000 == 0 || ri(self, me + 0x2a0) > 0 || !self.ai_chance(ai, 8) {
                        l = 0x1635c8;
                        continue;
                    }
                    if ri(self, opp + 0x128) < 0 {
                        let a0v = ri(self, opp + 0x21c);
                        if !(a0v.wrapping_mul(5) < ri(self, opp + 0x274)) && !((a0v << 5) < ri(self, opp + 0x278)) {
                            l = 0x1635c8;
                            continue;
                        }
                    }
                    let i = self.f_1399bc(ai) & 7;
                    s6 = self.ram.r16(0x001f_65c0 + i * 2) as u32;
                    l = 0x1635c4;
                }
                0x1635c4 => {
                    h(self, 4, 0);
                    l = 0x1635c8;
                }
                // the buttons stored: the dash flag when shy (0x80) after 0x5a frames or at a low skill
                _ => {
                    let w = r(self, ai);
                    if (w & 0x80 != 0 || self.ram.ri16(ai + 0x16) < 0x5b) && self.ai_skill() >= 0xc0 {
                    } else {
                        let w = r(self, ai);
                        set(self, ai, w | 0x80);
                    }
                    let v1 = r(self, ai);
                    if v1 & 1 != 0 {
                        s6 |= 0x400;
                    }
                    if v1 & 0x4000_0000 != 0 {
                        s6 &= 0xffff_fbef;
                    } else if ri(self, ai) < 0 {
                        s6 &= 0xffff_ffef;
                    }
                    h(self, 0x14, s6);
                    let c = self.ram.r16(ai + 0x16) as u32;
                    h(self, 0x16, c.wrapping_add(1));
                    return;
                }
            }
        }
    }

    /// 0x165b48: the CPU player's quick decision (script ctx a0; a2 non zero: keep the buttons it presses): a
    /// throw escape (0xc0), a guard or block (0x10 / 0x8010), a beast change (0x20), a beast attack (0x80 / 0xc0),
    /// a dash (0x4010 / 0x8010) by its flags (+0) and both fighters' state, into its buttons (+0x14).
    pub(crate) fn f_165b48(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a1;
        let me = self.ram.r32(self.ram.r32(a0 + 0x10) + 0x38);
        self.cpu_fighter = me;
        let opp = self.ram.r32(me + 0x24);
        let ai = self.ram.r32(a0 + 0x14);
        if self.ram.ri16(AI_STOP) != 0 {
            return;
        }
        let r = |m: &Self, a: u32| m.ram.r32(a);
        let ri = |m: &Self, a: u32| m.ram.ri32(a);
        let mut s1: u32 = if a2 != 0 { self.ram.r16(ai + 0x14) as u32 } else { 0 };
        let v1 = r(self, me + 0x128);
        if v1 & 0xc000_0000 == 0 {
            // 0: to the opponent check (0x165c04), 1: done (0x165c7c)
            let mut done = false;
            if v1 & 0x8000 != 0 && r(self, ai) & 0x400_0000 != 0 {
                let mut check = true;
                if r(self, opp + 0x128) & 0x2000_0000 == 0 && ri(self, me + 0x2b0) > 0 {
                    s1 = 0xc0;
                    done = true;
                    check = false;
                }
                if check && r(self, me + 0x128) & 0x10_0000 != 0 && r(self, me + 0x13c) & 0x10 != 0 {
                    s1 = 0xc0;
                    done = true;
                }
            }
            if !done && ri(self, opp + 0x128) < 0 && r(self, opp + 0x134) & 0x2_0000 != 0 {
                if !((ri(self, opp + 0x21c) << 1) < ri(self, opp + 0x274)) {
                    let x = self.ram.rf32(me + 0x1a8);
                    if self.ai_cmpd(x, D400) < 0 && ri(self, opp + 0x278) <= 0 {
                        s1 |= if r(self, me + 0x124) & 1 != 0 { 0x10 } else { 0x8010 };
                    }
                }
            }
        }
        if r(self, ai) & 0x200_0000 != 0 && self.ram.ri16(me + 0x12) == 0 {
            let v = self.f_13d6a0(me);
            if v != 0 && self.ram.r16(ai + 0x16) & 1 != 0 {
                s1 |= 0x20;
            }
        }
        if r(self, ai) & 0x100_0000 != 0
            && ri(self, opp + 0x128) < 0
            && !((ri(self, opp + 0x21c) << 1) < ri(self, opp + 0x274))
            && r(self, opp + 0x270) != 0
            && r(self, opp + 0x280) != 0
        {
            let d = self.ai_dbl(0x0020_1860);
            let x = self.ram.rf32(me + 0x1a8);
            if self.ai_cmpd(x, d) < 0 {
                s1 |= 0x80;
            }
        }
        let v1 = r(self, ai);
        if v1 & 0x3800_0000 != 0 {
            let a0v = ((v1 >> 27) & 7) as i32;
            let a1v = r(self, me + 0x128);
            if a1v & 0x200_0000 != 0
                && r(self, me + 0x138) & 0x80_0000 != 0
                && !((self.ram.ri16(opp + 0x14c) as i32) < a0v)
                && a1v & 0x8000 != 0
                && ri(self, me + 0x2a0) <= 0
            {
                s1 |= 0xc0;
            }
        }
        let a0v = r(self, ai);
        if a0v & 0x80_0000 != 0 && ri(self, me + 0x2ac) > 0 && r(self, me + 0x128) & 0x8000 != 0 {
            s1 = if a0v & 0x4000 != 0 { 0x8010 } else { 0x4010 };
            self.ram.w32(ai, a0v ^ 0x4000);
        }
        s1 |= 0x400;
        if r(self, ai) & 0x4000_0000 != 0 {
            s1 &= 0xffff_fbef;
        } else if ri(self, ai) < 0 {
            s1 &= 0xffff_ffef;
        }
        self.ram.w16(ai + 0x14, s1 as u16);
        let c = self.ram.r16(ai + 0x16);
        self.ram.w16(ai + 0x16, c.wrapping_add(1));
    }

    /// 0x17c89c: the pad record a0 emptied (no buffer, no flags, counts 0).
    pub(crate) fn f_17c89c(&mut self, a0: u32) {
        self.ram.w32(a0 + 4, 0);
        self.ram.w32(a0 + 8, 0);
        self.ram.w32(a0, 0);
        self.ram.w32(a0 + 0x14, 0);
        self.ram.w32(a0 + 0x10, 0);
        self.ram.w16(a0 + 0xe, 0);
        self.ram.w16(a0 + 0xc, 0);
    }

    /// 0x17c8bc: the pad record a0 set up for recording with flags a2: when a3, a buffer of a1 + 2 bytes from the
    /// pool (a1 / 2 entries).
    pub(crate) fn f_17c8bc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if a3 != 0 {
            let b = self.f_123544(POOL, a1.wrapping_add(2));
            self.ram.w32(a0 + 4, b);
            self.ram.wi32(a0 + 8, (a1 as i32) / 2);
        }
        self.ram.w32(a0, a2);
        self.ram.w32(a0 + 0x14, 0);
        self.ram.w32(a0 + 0x10, 0);
        self.ram.w16(a0 + 0xe, 0);
        self.ram.w16(a0 + 0xc, 0);
    }

    /// 0x17c930: the pad record a0 set to play the recording a1 (a2 bytes) with flags a3 (and 0x20000000 ready).
    pub(crate) fn f_17c930(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.ram.w32(a0 + 4, a1);
        self.ram.w32(a0 + 8, a2);
        self.ram.w32(a0, a3 | 0x2000_0000);
        self.ram.wi32(a0 + 0x10, (a2 as i32) / 2);
    }

    /// 0x17c958: pad buttons (a0) packed into a recording's byte (0x1000 1, 0x4000 2, 0x8000 4, 0x2000 8, 0x80
    /// 0x10, 0x40 0x20, 0x20 0x40, 8 0x80).
    pub(crate) fn f_17c958(&mut self, a0: u32) -> u32 {
        let a0 = a0 & 0xffff;
        let mut v = 0;
        for (b, o) in [(0x1000, 1), (0x4000, 2), (0x8000, 4), (0x2000, 8), (0x80, 0x10), (0x40, 0x20), (0x20, 0x40), (8, 0x80)] {
            if a0 & b != 0 {
                v |= o;
            }
        }
        v
    }

    /// 0x17c9c8: a recording's byte (a0) unpacked into pad buttons (the reverse of 0x17c958).
    pub(crate) fn f_17c9c8(&mut self, a0: u32) -> u32 {
        let a0 = a0 & 0xff;
        let mut v = 0;
        for (b, o) in [(1, 0x1000), (2, 0x4000), (4, 0x8000), (8, 0x2000), (0x10, 0x80), (0x20, 0x40), (0x40, 0x20), (0x80, 8)] {
            if a0 & b != 0 {
                v |= o;
            }
        }
        v
    }

    /// The pad record's (a0) entry n written: the buttons' byte and the frames count (+0xc) in its high byte.
    fn pad_rec_put(&mut self, a0: u32, buttons: u32) {
        let v = self.f_17c958(buttons) | (self.ram.r16(a0 + 0xc) as u32) << 8;
        let at = self.ram.r32(a0 + 0x10).wrapping_mul(2).wrapping_add(self.ram.r32(a0 + 4));
        self.ram.w16(at, v as u16);
    }

    /// The pad record's (a0) frames total (+0x14) less the entry at n (its frames + 1), when it loops (0x40000000).
    fn pad_rec_unloop(&mut self, a0: u32, n: u32) {
        let e = self.ram.r16(n.wrapping_mul(2).wrapping_add(self.ram.r32(a0 + 4))) as u32;
        let v = self.ram.r32(a0 + 0x14).wrapping_sub((e >> 8) + 1);
        self.ram.w32(a0 + 0x14, v);
    }

    /// 0x17ca38: one frame of the pad a1 recorded into the record a0 (entries of buttons and repeat counts): 0, -1
    /// when the record is full (the end written), 1 when it is full and loops (back to its start).
    pub(crate) fn f_17ca38(&mut self, a0: u32, a1: u32) -> u32 {
        let s1 = a1 & 0xf0e8;
        if self.ram.ri32(a0 + 0x10) < self.ram.ri32(a0 + 8) {
            if s1 == self.ram.r16(a0 + 0xe) as u32 {
                if self.ram.r16(a0 + 0xc) < 0xff {
                    let c = self.ram.r16(a0 + 0xc);
                    self.ram.w16(a0 + 0xc, c.wrapping_add(1));
                } else {
                    if self.ram.r32(a0) & 0x4000_0000 != 0 {
                        let n = self.ram.r32(a0 + 0x10);
                        self.pad_rec_unloop(a0, n);
                    }
                    self.pad_rec_put(a0, s1);
                    self.ram.w16(a0 + 0xc, 0);
                    let n = self.ram.r32(a0 + 0x10).wrapping_add(1);
                    self.ram.w32(a0 + 0x10, n);
                }
            } else {
                let v0 = self.ram.r32(a0);
                if (v0 as i32) >= 0 {
                    self.ram.w32(a0, v0 | 0x8000_0000);
                    self.ram.w16(a0 + 0xe, s1 as u16);
                    self.ram.w16(a0 + 0xc, 0);
                    self.ram.w32(a0 + 0x14, 0);
                } else {
                    if self.ram.r32(a0) & 0x4000_0000 != 0 {
                        let n = self.ram.r32(a0 + 0x10);
                        self.pad_rec_unloop(a0, n);
                    }
                    let b = self.ram.r16(a0 + 0xe) as u32;
                    self.pad_rec_put(a0, b);
                    let n = self.ram.r32(a0 + 0x10).wrapping_add(1);
                    self.ram.w32(a0 + 0x10, n);
                    self.ram.w16(a0 + 0xe, s1 as u16);
                    self.ram.w16(a0 + 0xc, 0);
                }
            }
            let t = self.ram.r32(a0 + 0x14).wrapping_add(1);
            self.ram.w32(a0 + 0x14, t);
            return 0;
        }
        if self.ram.r32(a0) & 1 == 0 {
            let at = self.ram.r32(a0 + 8).wrapping_mul(2).wrapping_add(self.ram.r32(a0 + 4));
            self.ram.w16(at, 0xffff);
            self.ram.w16(a0 + 0xc, 0);
            self.ram.w16(a0 + 0xe, 0);
            let w = self.ram.r32(a0);
            self.ram.w32(a0, w | 0x2000_0000);
            u32::MAX
        } else {
            let w = self.ram.r32(a0);
            self.ram.w32(a0, w | 0x4000_0000);
            self.ram.w32(a0 + 0x10, 0);
            self.ram.w16(a0 + 0xe, s1 as u16);
            1
        }
    }

    /// 0x17cc20: the recording into the pad record a0 ended (the last entry and the end mark written, ready to
    /// play): its frames total (+0x14), less 1 when it was already ended or full.
    pub(crate) fn f_17cc20(&mut self, a0: u32) -> u32 {
        let n = self.ram.r32(a0 + 0x10);
        if (n as i32) < self.ram.ri32(a0 + 8) {
            if self.ram.r32(a0) & 0x4000_0000 != 0 {
                self.pad_rec_unloop(a0, n);
            }
            let b = self.ram.r16(a0 + 0xe) as u32;
            self.pad_rec_put(a0, b);
            let n = self.ram.r32(a0 + 0x10).wrapping_add(1);
            self.ram.w32(a0 + 0x10, n);
            if self.ram.r32(a0) & 0x4000_0000 != 0 {
                self.pad_rec_unloop(a0, n);
            }
            let at = self.ram.r32(a0 + 0x10).wrapping_mul(2).wrapping_add(self.ram.r32(a0 + 4));
            self.ram.w16(at, 0xffff);
            self.ram.w16(a0 + 0xc, 0);
            self.ram.w16(a0 + 0xe, 0);
            let w = self.ram.r32(a0);
            self.ram.w32(a0, w | 0x2000_0000);
            return self.ram.r32(a0 + 0x14);
        }
        if self.ram.r32(a0) & 0x2000_0000 == 0 {
            let at = self.ram.r32(a0 + 8).wrapping_mul(2).wrapping_add(self.ram.r32(a0 + 4));
            self.ram.w16(at, 0xffff);
            self.ram.w16(a0 + 0xc, 0);
            self.ram.w16(a0 + 0xe, 0);
            let w = self.ram.r32(a0);
            self.ram.w32(a0, w | 0x2000_0000);
        }
        self.ram.r32(a0 + 0x14).wrapping_sub(1)
    }

    /// 0x17cd70: the pad record's (a0) progress in percent (a1 0: entries of the buffer, 1: frames played of the
    /// entries, else frames of the buffer); 0x40000000 when it loops.
    pub(crate) fn f_17cd70(&mut self, a0: u32, a1: u32) -> u32 {
        let v = self.ram.r32(a0) & 0x4000_0000;
        if v != 0 {
            return v;
        }
        let (n, d) = if a1 == 1 {
            (self.ram.ri32(a0 + 0x14).wrapping_mul(100), self.ram.ri32(a0 + 0x10))
        } else if a1 == 0 {
            (self.ram.ri32(a0 + 0x10).wrapping_mul(100), self.ram.ri32(a0 + 8))
        } else {
            (self.ram.ri32(a0 + 0x14).wrapping_mul(100), self.ram.ri32(a0 + 8))
        };
        if d == 0 { 0 } else { n.wrapping_div(d) as u32 }
    }

    /// 0x17cdd0: the pad record's (a0) next frame played: the buttons (0xffff when it has no recording or it ended),
    /// started on the first call (from the loop point when it loops).
    pub(crate) fn f_17cdd0(&mut self, a0: u32) -> u32 {
        if self.ram.r32(a0 + 4) == 0 {
            return 0xffff;
        }
        let v1 = self.ram.r32(a0);
        if v1 & 0x2000_0000 == 0 {
            return 0xffff;
        }
        if v1 & 0x1000_0000 == 0 {
            if v1 & 1 != 0 && v1 & 0x4000_0000 != 0 && self.ram.ri32(a0 + 0x10).wrapping_add(1) < self.ram.ri32(a0 + 8) {
                let n = self.ram.r32(a0 + 0x10).wrapping_add(1);
                self.ram.w32(a0 + 0x14, n);
            } else {
                self.ram.w32(a0 + 0x14, 0);
            }
            self.ram.w16(a0 + 0xc, 0);
            self.ram.w16(a0 + 0xe, 0);
            let w = self.ram.r32(a0);
            self.ram.w32(a0, w | 0x1000_0000);
        }
        let c = self.ram.r16(a0 + 0xc);
        if c != 0 {
            self.ram.w16(a0 + 0xc, c.wrapping_sub(1));
            return self.ram.r16(a0 + 0xe) as u32;
        }
        let i = self.ram.r32(a0 + 0x14);
        let e = self.ram.r16(i.wrapping_mul(2).wrapping_add(self.ram.r32(a0 + 4))) as u32;
        if e == 0xffff {
            return 0xffff;
        }
        self.ram.w16(a0 + 0xc, (e >> 8) as u16);
        let b = self.f_17c9c8(e & 0xff);
        self.ram.w16(a0 + 0xe, b as u16);
        let b = b & 0xffff;
        let t = self.ram.r32(a0 + 0x14).wrapping_add(1);
        self.ram.w32(a0 + 0x14, t);
        if self.ram.ri32(a0 + 8) < t as i32 {
            self.ram.w32(a0 + 0x14, 0);
        }
        b
    }

    /// 0x17cfa4: the pad buttons a2 as the fighter a1 sees them (the player a0's button configuration at 0x1f5c48,
    /// by its +4), left and right swapped when the fighter faces the camera's left (its +0x190 against the
    /// camera's direction); 0 when the player's flag 0x10.
    pub(crate) fn f_17cfa4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let s1 = a2 & 0xffff;
        let y = self.ram.rf32(0x001f_4558);
        let x = self.ram.rf32(0x001f_4578);
        let v1 = self.f_120c5c(y, x).wrapping_neg();
        if self.ram.r32(a0) & 0x10 != 0 {
            return 0;
        }
        let s0 = (v1.wrapping_add(self.ram.r32(a1 + 0x190)) as i16) >= 0;
        let cfg = ((self.ram.ri16(a0 + 4) as i32) << 4) as u32;
        let s2 = self.f_13df38(cfg.wrapping_add(0x001f_5c48), s1) & 0xffff;
        if !s0 {
            return s2;
        }
        let mut s1 = s2 & 0x5fff;
        if s2 & 0x8000 != 0 {
            s1 |= 0x2000;
        }
        if s2 & 0x2000 != 0 {
            s1 |= 0x8000;
        }
        s1
    }

    /// 0x11a3c0: F_IsFile, by its effect: 0 when the game's file named at a0 exists (or a0 is 0), -1 when not
    /// (the program asks the CD's index or the host; the engine its `files`).
    pub(crate) fn f_11a3c0(&mut self, a0: u32) -> u32 {
        if a0 == 0 {
            return 0;
        }
        let name = self.ram.cstr(a0);
        if self.files.read(&name).is_some() { 0 } else { u32::MAX }
    }

    /// 0x11a304: F_LoadMalloc: the game's file named at a0 loaded into a block of the pool, its size at a1; the
    /// block (0 and the size 0 when the file is missing or memory is short, with the program's messages).
    pub(crate) fn f_11a304(&mut self, a0: u32, a1: u32) -> u32 {
        let name = self.ram.cstr(a0);
        let s1 = self.files.read(&name).map(|b| b.len() as u32).unwrap_or(0);
        if s1 == 0 {
            self.f_1ebbd8(0x001f_c608);
            self.ram.w32(a1, 0);
            return 0;
        }
        let s0 = self.f_123544(POOL, s1);
        if s0 == 0 {
            self.f_1ebbd8(0x001f_c530);
            self.ram.w32(a1, 0);
            return 0;
        }
        self.ram.w32(a1, s1);
        self.f_119bf0(a0, s0);
        s0
    }
}
