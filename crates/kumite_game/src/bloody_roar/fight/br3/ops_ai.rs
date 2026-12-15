//! Op 2c, the CPU players' script op (engine addition): its sub-op handlers as the program's 0x160098 runs them.
//!
//! The handler works on the script's fighter (`me`: the owner's +0x38), its opponent (`opp`: the fighter's +0x24),
//! the CPU player's block (`ai`: the script's `ctx + 0x14`, see `prog::w_ai`) and its pad record (`ai + 0x58`).
//! Sub-ops: 00..0c branches (on the last result, weighted random choices, the skill), 20..27 buttons pressed for
//! a while, 30..35 waits, 40..59 waits on the fighters' state, 80..bc the fighters' state as the result (80..9c
//! the fighter, a0..bc the opponent), c0..c5 distances compared, d0..da gauges, e0..ec the decision step, the pad
//! records and their files, f0 the quick decision.
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::if_same_then_else)]

use super::ram::Ram;
use super::ram_map::POOL;
use super::vm::{T_R19, T_RESULT, T_SP};
use super::Machine;

/// The pointer to the fight's settings (its +0x1c the CPU players' skill).
const SETTINGS: u32 = 0x001f_54f4;
/// The program's small epsilons of the distance comparisons (0x20c0d4..0x20c0e8) and the beast gauge's full value.
const EPS_33: u32 = 0x0020_c0d4;
const EPS_C0_UP: u32 = 0x0020_c0d8;
const EPS_DOWN: u32 = 0x0020_c0dc;
const EPS_C4_UP: u32 = 0x0020_c0e0;
const EPS_C5_UP: u32 = 0x0020_c0e4;
const EPS_C5_DOWN: u32 = 0x0020_c0e8;
const GAUGE_FULL: u32 = 0x0020_c0ec;
/// 400.0 as a double (the program's inline constant).
const D400: u64 = 0x4079_0000_0000_0000;
/// The CPU players' table file names and pad file formats (0x18 apart: the common one, then by character).
const TABLE_NAMES: u32 = 0x0020_0b28;
const PAD_NAMES: u32 = 0x0020_0c90;

/// The word holding the stack pointer of the stack buffers (shared with `prog::b13b`) and the stack's top.
const STACK_PTR: u32 = 0x01ff_fff0;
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

/// VU0's distance of two points (VSUB, VMUL.xyz, VADDy.x, VADDz.x, VSQRT).
fn vdist(a: [f32; 4], b: [f32; 4]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let x = d[0] * d[0] + d[1] * d[1];
    (x + d[2] * d[2]).abs().sqrt()
}

impl Machine {
    /// The CPU players' skill (the fight's settings +0x1c).
    fn ai_level(&self) -> i32 {
        // (engine: a fighter's own skill, `cpu`)
        self.cpu_skill_of(self.ram.ri32(self.ram.r32(SETTINGS) + 0x1c))
    }

    /// (a float as a double) compared with a double: -1, 0, 1 (0x1ea918, 0x1e9a78).
    fn ai_cmp(&mut self, x: f32, d: u64) -> i32 {
        let a = self.f_1ea918(x);
        self.f_1e9a78(a, d) as i32
    }

    /// A choice table's weight bonus by its kind byte (8: skill / 32, 4: skill / 64, 0x10: skill / 16).
    fn ai_bonus(&self, kind: u8) -> i32 {
        match kind {
            8 => self.ai_level() >> 5,
            4 => self.ai_level() >> 6,
            0x10 => self.ai_level() >> 4,
            _ => 0,
        }
    }

    /// A code offset of the script as an address (0 stays 0).
    fn ai_target(&self, ctx: u32, t: u32) -> u32 {
        if t == 0 {
            0
        } else {
            t.wrapping_add(self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c))
        }
    }

    fn ai_push(&mut self, regs: u32, w: u32) {
        let sp = self.ram.r32(regs + T_SP).wrapping_sub(4);
        self.ram.w32(regs + T_SP, sp);
        self.ram.w32(sp, w);
    }

    fn ai_pop(&mut self, regs: u32) -> u32 {
        let sp = self.ram.r32(regs + T_SP);
        let v = self.ram.r32(sp);
        self.ram.w32(regs + T_SP, sp.wrapping_add(4));
        v
    }

    /// The weighted random choice of sub-ops 2 / 0xa (`bonus`: 4 / 0xc) over the `n` entries at `p` (8 bytes:
    /// +2 the weight, +3 the bonus kind, +4 the code offset): the entry's index.
    fn ai_pick(&mut self, ai: u32, p: u32, n: u32, bonus: bool) -> u32 {
        let mut w: Vec<i32> = (0..n)
            .map(|i| {
                let e = p.wrapping_add(i.wrapping_mul(8));
                let b = if bonus { self.ai_bonus(self.ram.r8(e + 3)) } else { 0 };
                (self.ram.r8(e + 2) as i32 + b).wrapping_mul(10)
            })
            .collect();
        // (engine: the CPU's variety, `cpu`)
        self.cpu_even_out(&mut w);
        let wk = |k: u32| w.get(k as usize).copied().unwrap_or(0);
        let sum = w.iter().fold(0i32, |a, x| a.wrapping_add(*x));
        let mut v = self.f_139a10(ai, 0, sum as u32) as i32;
        if bonus {
            let mut k = 0u32;
            loop {
                v = v.wrapping_sub(wk(k));
                k += 1;
                if v < 0 {
                    break;
                }
            }
            k - 1
        } else {
            v = v.wrapping_sub(wk(0));
            let mut k = 0u32;
            if v >= 0 {
                k = 1;
                loop {
                    v = v.wrapping_sub(wk(k));
                    if v < 0 {
                        break;
                    }
                    k += 1;
                }
            }
            k
        }
    }

    /// The fighter `f`'s two node positions (6 and, for the second, the nodes 6 and 3 of `g`) nearest distance.
    fn ai_node(&mut self, f: u32, node: u32) -> [f32; 4] {
        if let Some(nodes) = &self.cpu_nodes {
            return nodes[usize::from(self.ram.r16(f + 4) == 1)][usize::from(node == 6)];
        }
        let m = self.ram.r32(f + 0x110);
        let i = self.f_16e40c(m, node);
        let m = self.ram.r32(f + 0x110);
        self.ram.rv4((i << 6).wrapping_add(self.ram.r32(m + 0x1c)).wrapping_add(0x30))
    }

    /// Op 2c (0x160098, 241 sub-ops): the CPU players' instructions.
    pub(super) fn op_ai(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let me = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x38);
        self.cpu_fighter = me;
        let opp = self.ram.r32(me + 0x24);
        let ai = self.ram.r32(ctx + 0x14);
        let rec = ai + 0x58;
        let r = |m: &Self, a: u32| m.ram.r32(a);
        let ri = |m: &Self, a: u32| m.ram.ri32(a);
        let res = self.ram.ri32(regs + T_RESULT);
        let set = |m: &mut Self, v: u32| m.ram.w32(regs + T_RESULT, v);
        let b2 = self.ram.r8(ip + 2);
        let b3 = self.ram.r8(ip + 3);
        // the buttons the CPU player presses (half at +0x14)
        let btn = |m: &Self| m.ram.r16(ai + 0x14) as u32;
        let set_btn = |m: &mut Self, v: u32| m.ram.w16(ai + 0x14, v as u16);
        // the fighter (sub-ops 0x80.. / 0x40..) or the opponent (0xa0.. / 0x50..)
        let who = |s: u8| if s & 0xf0 == 0x50 { opp } else { me };
        Some(match sub {
            // jump to the code offset at +4 (result 0) or +8, else on
            0 => {
                let t = if res == 0 { r(self, ip + 4) } else { r(self, ip + 8) };
                let t = self.ai_target(ctx, t);
                if t == 0 {
                    ip + 0xc
                } else {
                    t
                }
            }
            // jump by the result's sign (+4 positive, +8 zero, +0xc negative), else on
            1 => {
                let t = if res > 0 {
                    r(self, ip + 4)
                } else if res < 0 {
                    r(self, ip + 0xc)
                } else {
                    r(self, ip + 8)
                };
                let t = self.ai_target(ctx, t);
                if t == 0 {
                    ip + 0x10
                } else {
                    t
                }
            }
            // jump to a weighted random entry (4: weights with the skill's bonus), else past the table
            2 | 4 => {
                let n = b2 as u32;
                let p = ip + 4;
                let k = self.ai_pick(ai, p, n, sub == 4);
                let t = self.ai_target(ctx, r(self, p.wrapping_add(k.wrapping_mul(8)) + 4));
                if t != 0 {
                    t
                } else {
                    p + n * 8
                }
            }
            // jump to the first entry whose skill is at least the CPU players' skill
            3 => {
                let n = b2 as u32;
                let mut p = ip + 4;
                let mut i = 0u32;
                while i < n {
                    let e = p + i * 8;
                    if !((self.ram.r8(e + 2) as i32) < self.ai_level()) {
                        let t = r(self, e + 4);
                        p += n * 8;
                        if t != 0 {
                            p = self.ai_target(ctx, t);
                        }
                        break;
                    }
                    i += 1;
                }
                if i == n {
                    p + n * 8
                } else {
                    p
                }
            }
            // calls: to +4 (result non 0: +8)
            8 | 9 => {
                let ret = ip + if sub == 8 { 0xc } else { 0x10 };
                let t = if sub == 8 {
                    if res != 0 {
                        r(self, ip + 8)
                    } else {
                        r(self, ip + 4)
                    }
                } else if res > 0 {
                    r(self, ip + 4)
                } else if res == 0 {
                    r(self, ip + 8)
                } else {
                    r(self, ip + 0xc)
                };
                self.ai_push(regs, ret);
                let t = self.ai_target(ctx, t);
                if t != 0 {
                    t
                } else {
                    self.ai_pop(regs)
                }
            }
            // calls to a weighted random entry (0xc with the skill's bonus)
            0xa | 0xc => {
                let n = b2 as u32;
                let p = ip + 4;
                let k = self.ai_pick(ai, p, n, sub == 0xc);
                self.ai_push(regs, p + n * 8);
                let t = self.ai_target(ctx, r(self, p.wrapping_add(k.wrapping_mul(8)) + 4));
                if t != 0 {
                    t
                } else {
                    self.ai_pop(regs)
                }
            }
            // a call to the first entry whose skill is at least the CPU players' skill
            0xb => {
                let n = b2 as u32;
                let p = ip + 4;
                self.ai_push(regs, p + n * 8);
                let mut i = 0u32;
                let mut to = 0;
                while i < n {
                    let e = p + i * 8;
                    if !((self.ram.r8(e + 2) as i32) < self.ai_level()) {
                        let t = r(self, e + 4);
                        to = if t == 0 { self.ai_pop(regs) } else { self.ai_target(ctx, t) };
                        break;
                    }
                    i += 1;
                }
                if i != n {
                    to
                } else {
                    self.ai_pop(regs)
                }
            }
            // the buttons at +4 pressed for the frames at +6
            0x20 => {
                let mut c = r(self, ai + 8);
                if c == 0 {
                    self.ram.wi32(ai + 8, self.ram.ri16(ip + 6) as i32 + 1);
                    c = r(self, ai + 8);
                }
                let c = c.wrapping_sub(1);
                self.ram.w32(ai + 8, c);
                if (c as i32) < 1 {
                    self.ram.w32(ai + 8, 0);
                    return Some(ip + 8);
                }
                let v = btn(self) | self.ram.r16(ip + 4) as u32;
                set_btn(self, v);
                0
            }
            // the buttons at +4 pressed for the frames at +6, a guard taken by chance meanwhile
            0x21 => self.ai_hold_guard(ai, me, opp, ip),
            // the buttons at +4 pressed for a random time by the skill
            0x22 => {
                let mut c = r(self, ai + 8);
                if c == 0 {
                    let k = 0x100 - self.ai_level();
                    let a = self.f_1399bc(ai) & 0xff;
                    let b = self.f_1399bc(ai) & 0xff;
                    let d = self.f_1399bc(ai) & 0xff;
                    let mut v = k.wrapping_mul((a + b + d) as i32);
                    if v < 0 {
                        v += 0x1fff;
                    }
                    self.ram.wi32(ai + 8, (v >> 13) + 1);
                    c = r(self, ai + 8);
                }
                let c = c.wrapping_sub(1);
                self.ram.w32(ai + 8, c);
                if (c as i32) < 1 {
                    self.ram.w32(ai + 8, 0);
                    return Some(ip + 8);
                }
                let v = btn(self) | self.ram.r16(ip + 4) as u32;
                set_btn(self, v);
                0
            }
            // the buttons set, cleared, added, masked
            0x23 => {
                set_btn(self, self.ram.r16(ip + 2) as u32);
                ip + 4
            }
            0x24 => {
                let v = btn(self) & !(self.ram.r16(ip + 2) as u32);
                set_btn(self, v);
                ip + 4
            }
            0x25 => {
                let v = btn(self) | self.ram.r16(ip + 2) as u32;
                set_btn(self, v);
                ip + 4
            }
            0x26 => {
                let v = btn(self) & self.ram.r16(ip + 2) as u32;
                set_btn(self, v);
                ip + 4
            }
            // waits while the opponent attacks near, a counter (0x2010) pressed when it fits
            0x27 => self.ai_counter(ai, me, opp, ip),
            // waits: the frames at +2, a random part (b2 / 256) of the frames, a random time by the skill
            0x30 | 0x31 | 0x32 | 0x35 => {
                let mut c = r(self, ai + 8);
                if c == 0 {
                    let v = match sub {
                        0x30 => self.ram.r16(ip + 2) as i32 + 1,
                        0x31 => {
                            let rv = self.f_1399bc(ai) & 0xff;
                            ((b2 as i32).wrapping_mul(rv as i32) >> 8) + 1
                        }
                        0x32 => {
                            let k = 0x100 - self.ai_level();
                            let a = self.f_1399bc(ai) & 0xff;
                            let b = self.f_1399bc(ai) & 0xff;
                            let d = self.f_1399bc(ai) & 0xff;
                            let mut v = k.wrapping_mul((a + b + d) as i32);
                            if v < 0 {
                                v += 0x1fff;
                            }
                            (v >> 13) + 1
                        }
                        _ => {
                            let rv = self.f_1399bc(ai);
                            let s0 = ((self.ai_level() >> 4).wrapping_mul((rv & 0xf) as i32)) >> 4;
                            (b2 as i32).wrapping_mul(s0) >> 4
                        }
                    };
                    self.ram.wi32(ai + 8, v);
                    c = r(self, ai + 8);
                }
                let c = c.wrapping_sub(1);
                self.ram.w32(ai + 8, c);
                if (c as i32) > 0 {
                    return Some(0);
                }
                self.ram.w32(ai + 8, 0);
                ip + 4
            }
            // waits while the opponent is in the air (0x800) and the fighter's height is past the operand
            0x33 | 0x34 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let f20 = self.ram.rf32(a);
                if r(self, opp + 0x128) & 0x800 == 0 {
                    return Some(next);
                }
                let y = self.ram.rf32(me + 0x1ac);
                let d = if sub == 0x33 { f20 - y } else { y - f20 };
                if self.ram.rf32(EPS_33) < d {
                    0
                } else {
                    next
                }
            }
            // waits on the fighter's (0x40..) or the opponent's (0x50..) state
            0x40 | 0x50 => {
                let f = who(sub);
                if ri(self, f + 0x128) >= 0 {
                    ip + 4
                } else if r(self, f + 0x274) != 0 {
                    0
                } else if r(self, f + 0x270) != 0 {
                    ip + 4
                } else {
                    0
                }
            }
            0x41 | 0x51 => {
                let f = who(sub);
                if ri(self, f + 0x128) >= 0 || ri(self, f + 0x278) > 0 {
                    ip + 4
                } else {
                    0
                }
            }
            0x42 | 0x52 => {
                let f = who(sub);
                if r(self, f + 0x128) & 0x8000_0000 == 0 {
                    ip + 4
                } else {
                    0
                }
            }
            0x43 | 0x53 => {
                let f = who(sub);
                if ri(self, f + 0x128) >= 0 || r(self, f + 0x13c) & 0x100_0000 == 0 {
                    ip + 4
                } else {
                    0
                }
            }
            0x44 | 0x54 => {
                let f = who(sub);
                if ri(self, f + 0x128) >= 0 || r(self, f + 0x13c) & 0x4000 != 0 {
                    ip + 4
                } else {
                    0
                }
            }
            0x45 | 0x55 => {
                let f = who(sub);
                let s3 = self.ram.r16(ip + 6) as u32;
                if ri(self, f + 0x128) >= 0 || r(self, f + 0x234) == s3 {
                    ip + 4
                } else {
                    0
                }
            }
            0x46 | 0x56 => {
                let f = who(sub);
                if r(self, f + 0x128) & 0x800 != 0 && r(self, f + 0x12c) & 0x100 == 0 {
                    0
                } else {
                    ip + 4
                }
            }
            0x47 | 0x57 => {
                let f = who(sub);
                if r(self, f + 0x128) & 0x8000 == 0 {
                    ip + 4
                } else {
                    0
                }
            }
            0x48 | 0x58 => {
                let f = who(sub);
                if r(self, f + 0x128) & 0x200 == 0 {
                    ip + 4
                } else {
                    0
                }
            }
            0x49 | 0x59 => {
                let f = who(sub);
                if r(self, f + 0x12c) & 0x4000 == 0 {
                    0
                } else {
                    ip + 4
                }
            }
            // the fighter's (0x80..) or the opponent's (0xa0..) state as the result
            0x80..=0x9c | 0xa0..=0xbc => {
                let f = if sub >= 0xa0 { opp } else { me };
                let w = r(self, f + 0x128);
                let neg = (w as i32) < 0;
                let v = match sub & 0x1f {
                    0 => w & 0x8000,
                    1 => {
                        if w & 0x200 != 0 {
                            0
                        } else {
                            w & 0x1000_0000
                        }
                    }
                    2 => w & 0x800,
                    3 => (((w as i32) >> 0xb) as u32 ^ 1) & 1,
                    4 => w & 0x8000_0000,
                    5 => {
                        if neg {
                            (r(self, f + 0x274) != 0) as u32
                        } else {
                            0
                        }
                    }
                    6 => {
                        if !neg {
                            0
                        } else if r(self, f + 0x274) != 0 {
                            0
                        } else {
                            (r(self, f + 0x270) != 0) as u32
                        }
                    }
                    7 => {
                        if neg {
                            (ri(self, f + 0x278) > 0) as u32
                        } else {
                            0
                        }
                    }
                    8 => self.ram.ri16(f + 0x12) as i32 as u32,
                    9 => {
                        if neg {
                            (r(self, f + 0x13c) & 0x100_0000 != 0) as u32
                        } else {
                            0
                        }
                    }
                    0xa => {
                        if neg {
                            (r(self, f + 0x13c) & 0x200_0000 != 0) as u32
                        } else {
                            0
                        }
                    }
                    0xb => w & 1,
                    0xc => w & 0x10,
                    0xd => w & 0x20,
                    0xe => {
                        if !neg || ri(self, f + 0x278) > 0 {
                            1
                        } else {
                            0
                        }
                    }
                    0xf => self.f_13d6a0(f),
                    0x10 => {
                        if neg && ri(self, f + 0x274) > 0 {
                            if r(self, f + 0x12c) & 0x4_0080 != 0 {
                                0
                            } else {
                                (r(self, f + 0x134) & 0x4000_2000 == 0x4000_2000) as u32
                            }
                        } else {
                            0
                        }
                    }
                    0x11 => w & 0x30000,
                    0x12 => r(self, f + 0x12c) & 0x40_0000,
                    0x13 => r(self, f + 0x12c) & 0x10_0000,
                    0x14 => r(self, f + 0x12c) & 0x4_0000,
                    0x15 => {
                        if neg {
                            (r(self, f + 0x13c) & 0x4000 != 0) as u32
                        } else {
                            0
                        }
                    }
                    0x16 => r(self, f + 0x12c) & 0x100,
                    0x17 => r(self, f + 0x12c) & 0x400,
                    0x18 => {
                        if w & 0x200_0000 == 0 || r(self, f + 0x138) & 0x80_0000 == 0 || w & 0x8000 == 0 {
                            0
                        } else if ri(self, f + 0x2a0) < 1 {
                            1
                        } else {
                            0
                        }
                    }
                    0x19 => (w & 0x8008_0000 == 0x8008_0000) as u32,
                    0x1a => w & 0x200,
                    0x1b => r(self, f) & 0x4000,
                    _ => r(self, f + 0x12c) & 0x4000,
                };
                set(self, v);
                ip + 4
            }
            // the fighter's distance (0xc0) or height (0xc4) against the operand: 1 above, -1 below, 0 near
            0xc0 | 0xc4 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let f20 = self.ram.rf32(a);
                let (x, up) = if sub == 0xc0 { (self.ram.rf32(me + 0x1a8), EPS_C0_UP) } else { (self.ram.rf32(me + 0x1ac), EPS_C4_UP) };
                let v = if self.ram.rf32(up) < x - f20 {
                    1
                } else if self.ram.rf32(EPS_DOWN) < f20 - x {
                    u32::MAX
                } else {
                    0
                };
                set(self, v);
                next
            }
            // the toggle (flag 8) read when flag 0x10 is set: 1 / -1, else 0
            0xc1 => {
                let v1 = r(self, ai);
                if v1 & 0x10 == 0 {
                    set(self, 0);
                } else {
                    let v = if v1 & 8 == 0 {
                        self.ram.w32(ai, v1 | 8);
                        1
                    } else {
                        let w = r(self, ai);
                        self.ram.w32(ai, w & 0xffff_fff7);
                        u32::MAX
                    };
                    set(self, v);
                    let w = r(self, ai);
                    self.ram.w32(ai, w & 0xffff_ffef);
                }
                ip + 4
            }
            0xc2 => {
                let w = r(self, ai);
                self.ram.w32(ai, w | 0x10);
                self.ram.w16(ai + 4, 0);
                ip + 4
            }
            0xc3 => {
                set(self, (b2 as i32).wrapping_sub(self.ai_level()) as u32);
                ip + 4
            }
            // the nearest of the opponent's nodes 6 and 3 from the fighter's node 6 against the operand
            0xc5 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let f20 = self.ram.rf32(a);
                let p = self.ai_node(me, 6);
                let q = self.ai_node(opp, 6);
                let mut f21 = vdist(p, q);
                let q = self.ai_node(opp, 3);
                let f0 = vdist(p, q);
                if f0 < f21 {
                    f21 = f0;
                }
                let v = if self.ram.rf32(EPS_C5_UP) < f21 - f20 {
                    1
                } else if self.ram.rf32(EPS_C5_DOWN) < f20 - f21 {
                    u32::MAX
                } else {
                    0
                };
                set(self, v);
                next
            }
            // health (+0x14c) less the operand
            0xd0 | 0xd8 => {
                let f = if sub == 0xd8 { opp } else { me };
                let v = (self.ram.ri16(f + 0x14c) as i32).wrapping_sub(self.ram.r16(ip + 2) as i32);
                set(self, v as u32);
                ip + 4
            }
            // the beast gauge in percent less the operand
            0xd1 | 0xd9 => {
                let f = if sub == 0xd9 { opp } else { me };
                let g = ri(self, f + 0x264) as f32 * 100.0 / self.ram.rf32(GAUGE_FULL);
                let v = (g as i32).wrapping_sub(self.ram.r16(ip + 2) as i32);
                set(self, v as u32);
                ip + 4
            }
            // 1 when the fighter's move (+0x234) is the operand
            0xd2 | 0xda => {
                let f = if sub == 0xda { opp } else { me };
                let s3 = self.ram.r16(ip + 2) as u32;
                let v = if ri(self, f + 0x128) < 0 { (r(self, f + 0x234) == s3) as u32 } else { 0 };
                set(self, v);
                ip + 4
            }
            0xe0 => {
                self.f_162118(ctx, regs);
                ip + 4
            }
            0xe1 => {
                self.f_161e6c(ctx, ai);
                ip + 4
            }
            0xe2 => {
                self.f_161df4(ctx, ai);
                self.f_17c89c(rec);
                ip + 4
            }
            // the character's table file (chr/xxx/tbl00.bin) loaded to the block's +0x2c when it exists
            0xe3 => {
                let k = ((self.ram.r16(me + 0xe) as u32).wrapping_sub(1) << 16) as i32 >> 16;
                let name = TABLE_NAMES + 0x18 * if (k as u32) < 0xe { k as u32 + 1 } else { 0 };
                let sp = frame_enter(&mut self.ram, 0x20);
                self.ram.copy(sp, name, 0x12);
                if self.f_11a3c0(sp) == 0 {
                    let dst = r(self, ai + 0x2c);
                    self.f_119bf0(sp, dst);
                }
                frame_leave(&mut self.ram, sp, 0x20);
                ip + 4
            }
            // the pad recording (the operand's number) of the block's pad table played
            0xe4 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let tbl = r(self, ai + 0x28);
                if tbl == 0 {
                    return Some(next);
                }
                let e = r(self, a).wrapping_mul(8).wrapping_add(tbl);
                let (p, n) = (r(self, e), r(self, e + 4));
                self.f_17c930(rec, p, n, 0);
                next
            }
            // the pad record's next frame pressed (b3: the result 1 when it ended, else 0)
            0xe5 => {
                let v = self.f_17cdd0(rec);
                if b3 == 0 {
                    if v == 0xffff {
                        return Some(ip + 4);
                    }
                    let w = btn(self) | v;
                    set_btn(self, w);
                    return Some(0);
                }
                if v != 0xffff {
                    let w = btn(self) | v;
                    set_btn(self, w);
                    set(self, 0);
                } else {
                    set(self, 1);
                }
                ip + 4
            }
            // the pad file b2 (chr/xxx/padNN.bin) loaded into the block's pad table
            0xe6 => {
                if r(self, ai + 0x28) == 0 {
                    return Some(ip + 4);
                }
                let k = ((self.ram.r16(me + 0xe) as u32).wrapping_sub(1) << 16) as i32 >> 16;
                let fmt = PAD_NAMES + 0x18 * if (k as u32) < 0xe { k as u32 + 1 } else { 0 };
                let sp = frame_enter(&mut self.ram, 0x110);
                let buf = sp;
                let out = sp + 0x100;
                self.f_1ebd30(buf, fmt, [b2 as u32, 0, 0, 0, 0, 0]);
                let v = self.f_11a304(buf, out);
                let o = (b2 as u32) * 8;
                let t = r(self, ai + 0x28);
                self.ram.w32(o.wrapping_add(t), v);
                let t = r(self, ai + 0x28);
                let n = r(self, out) >> 1;
                self.ram.w32(o.wrapping_add(t) + 4, n);
                frame_leave(&mut self.ram, sp, 0x110);
                ip + 4
            }
            // the pad table's files given back
            0xe7 => {
                if r(self, ai + 0x28) != 0 {
                    for i in 0..16u32 {
                        let e = r(self, ai + 0x28) + i * 8;
                        let a1 = r(self, e);
                        if a1 != 0 {
                            self.f_123424(POOL, a1);
                            let e = r(self, ai + 0x28) + i * 8;
                            self.ram.w32(e, 0);
                            let e = r(self, ai + 0x28) + i * 8;
                            self.ram.w32(e + 4, 0);
                        }
                    }
                }
                ip + 4
            }
            // the pad record set up for recording (b2 2: its buffer given back)
            0xe8 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                if b2 != 2 {
                    let n = r(self, a);
                    self.f_17c8bc(rec, n, 0, b2 as u32);
                    return Some(next);
                }
                let a1 = r(self, rec + 4);
                if a1 == 0 {
                    return Some(next);
                }
                self.f_123424(POOL, a1);
                self.ram.w32(rec + 4, 0);
                self.ram.w32(rec + 8, 0);
                next
            }
            // the pad record: one frame recorded (b2: of the opponent's pad), ended, or its play flag cleared
            0xe9 => {
                if b3 == 2 {
                    let w = r(self, rec);
                    self.ram.w32(rec, w & 0xefff_ffff);
                } else if b3 != 0 {
                    self.f_17cc20(rec);
                } else {
                    let f = if b2 != 0 { opp } else { me };
                    let pad = self.ram.r16(f + 0x36e) as u32;
                    let v = self.f_17ca38(rec, pad);
                    set(self, v);
                }
                ip + 4
            }
            0xea => {
                let v = self.f_17cd70(rec, b3 as u32);
                self.ram.w32(regs + T_R19, v);
                self.ram.w32(regs + T_RESULT, v);
                ip + 4
            }
            // the operand's pad buttons with left and right swapped
            0xeb => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let mut v = r(self, a);
                if v & 0x2000 != 0 {
                    v = (v & 0xffff_dfff) | 0x8000;
                } else if v & 0x8000 != 0 {
                    v = (v & 0xffff_7fff) | 0x2000;
                }
                self.ram.w32(regs + T_R19, v);
                self.ram.w32(regs + T_RESULT, v);
                next
            }
            // the buttons copied from the opponent's CPU player (b2: its own) as the fighter sees them
            0xec => {
                let s3 = r(self, opp + 0x28);
                if s3 == 0 {
                    return Some(ip + 4);
                }
                let v = if b2 != 0 {
                    let b = btn(self);
                    self.f_17cfa4(me, me, b)
                } else {
                    let b = self.ram.r16(s3 + 0x14) as u32;
                    self.f_17cfa4(opp, me, b)
                };
                set_btn(self, v);
                let w = btn(self) & 0xfffc;
                set_btn(self, w);
                if b3 != 0 {
                    let w = r(self, s3);
                    self.ram.w32(s3, w | 0x10_0000);
                }
                ip + 4
            }
            0xf0 => {
                match b3 {
                    0 => self.f_165b48(ctx, regs, 0),
                    1 => self.f_165b48(ctx, regs, 1),
                    _ => self.f_162118(ctx, regs),
                }
                ip + 4
            }
            // the program's default: the instruction itself again (a sub-op it does not have)
            _ => return None,
        })
    }

    /// Op 2c.21: the buttons at +4 pressed for the frames at +6 (0x10000000: pressed, with 0x4000 when 0x10),
    /// while the opponent attacks a guard may be chosen by chance (flag 2), then its buttons kept by the
    /// opponent's state.
    fn ai_hold_guard(&mut self, ai: u32, me: u32, opp: u32, ip: u32) -> u32 {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        let ri = |m: &Self, a: u32| m.ram.ri32(a);
        if r(self, ai + 8) == 0 {
            self.ram.wi32(ai + 8, self.ram.ri16(ip + 6) as i32 + 1);
            let w = r(self, ai);
            self.ram.w32(ai, w & 0xffff_fffd);
        }
        if r(self, me + 0x12c) & 0x200_0000 != 0 {
            let c = self.ram.r16(ai + 6);
            self.ram.w16(ai + 6, c.wrapping_add(1));
        }
        let v1 = r(self, me + 0x128);
        let held = |m: &Self| m.ram.r16(ai + 0x14) as u32 | m.ram.ri16(ip + 4) as i32 as u32;
        if v1 & 0x1000_0000 != 0 {
            let mut s3 = held(self);
            if v1 & 0x10 != 0 {
                s3 |= 0x4000;
            }
            self.ram.w16(ai + 0x14, s3 as u16);
            return 0;
        }
        let c = r(self, ai + 8).wrapping_sub(1);
        self.ram.w32(ai + 8, c);
        if (c as i32) <= 0 {
            let w = r(self, ai);
            self.ram.w32(ai, w & 0xffff_fffd);
            self.ram.w32(ai + 8, 0);
            return ip + 8;
        }
        let mut s3 = held(self);
        if r(self, ai) & 2 == 0 {
            let ok = r(self, me + 0x12c) & 0x400 == 0 && r(self, opp + 0x12c) & 0x400 == 0 && r(self, opp + 0x134) & 0x2_0000 == 0 && ri(self, opp + 0x128) < 0;
            if ok {
                let x = self.ram.rf32(me + 0x1a8);
                if self.ai_cmp(x, D400) < 0 {
                    let v1 = ri(self, opp + 0x274);
                    if !(ri(self, opp + 0x21c) < v1) && v1 >= 0 {
                        let s0 = self.f_161f00(ai, 1) as i32;
                        let rv = (self.f_1399bc(ai) & 0xff) as i32;
                        if rv < s0 {
                            let w = r(self, ai);
                            self.ram.w32(ai, w | 2);
                        }
                    }
                }
            }
            if r(self, ai) & 2 == 0 {
                self.ram.w16(ai + 0x14, s3 as u16);
                return 0;
            }
        }
        if r(self, opp + 0x270) == 0 {
            let w = r(self, ai);
            self.ram.w32(ai, w & 0xffff_fffd);
        } else {
            s3 &= 0xffff_df1f;
            if r(self, opp + 0x134) & 0x80 != 0 {
                s3 &= 0xffff_bfff;
            } else if r(self, opp + 0x134) & 0x40 != 0 {
                s3 |= 0x4000;
            }
        }
        self.ram.w16(ai + 0x14, s3 as u16);
        0
    }

    /// Op 2c.27: on while the fighter is not on the move or far, else waits (0) while the opponent attacks, the
    /// counter buttons (0x2010) pressed when the opponent's attack fits (0x12c & 0x40000000: added).
    fn ai_counter(&mut self, ai: u32, me: u32, opp: u32, ip: u32) -> u32 {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        let ri = |m: &Self, a: u32| m.ram.ri32(a);
        let dbl = |m: &Self, a: u32| m.ram.r32(a) as u64 | (m.ram.r32(a + 4) as u64) << 32;
        if r(self, me + 0x128) & 0x8000 != 0 {
            return ip + 4;
        }
        let x = self.ram.rf32(me + 0x1a8);
        if self.ai_cmp(x, D400) > 0 {
            return ip + 4;
        }
        if ri(self, opp + 0x128) >= 0 {
            return ip + 4;
        }
        if r(self, opp + 0x270) == 0 && ri(self, opp + 0x278) >= 0 {
            return ip + 4;
        }
        if r(self, me + 0x12c) & 0x4000_0000 != 0 {
            if (ri(self, opp + 0x21c) << 1) < ri(self, opp + 0x274) {
                return 0;
            }
            let x = self.ram.rf32(me + 0x1a8);
            let d = dbl(self, 0x0020_1548);
            if self.ai_cmp(x, d) >= 0 {
                return 0;
            }
            if ri(self, opp + 0x274) <= 0 {
                if ri(self, opp + 0x278) >= 0 {
                    return 0;
                }
                if (ri(self, opp + 0x21c) << 2) as u32 & r(self, opp + 0x26c) != 0 {
                    return 0;
                }
            }
            if r(self, opp + 0x280) == 0 {
                return 0;
            }
            let v = self.ram.r16(ai + 0x14) | 0x2010;
            self.ram.w16(ai + 0x14, v);
            return 0;
        }
        let x = self.ram.rf32(me + 0x1a8);
        let d = dbl(self, 0x0020_1550);
        if self.ai_cmp(x, d) >= 0 {
            return 0;
        }
        if (ri(self, opp + 0x21c) << 1) < ri(self, opp + 0x274) {
            return 0;
        }
        if r(self, opp + 0x280) == 0 {
            return 0;
        }
        self.ram.w16(ai + 0x14, 0x2010);
        0
    }
}
