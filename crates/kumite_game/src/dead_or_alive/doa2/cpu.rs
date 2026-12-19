//! The CPU player (SLUS_200.71): per frame of a fight the input task runs 0x2040C8 for a side whose player +0 is 0
//! (instead of the set chooser 0x20CEF0). It picks the next action itself ([64DC28] -> +0x30; no pad) and keeps a
//! record 0x3B8288 + 0xF8 side: timers, adaptive weights (4 bytes and their u16 sum at +0x2A / +0x30, 0x20B5A8 /
//! 0x20B5F0 / 0x20B658), and a ring of the foe's last 16 actions at +0xA8 by +0xE8 (0x20BA20: it learns the
//! player's habits). Its parameters are 27-byte records of the executable ([64DCE8]); its data is the fighter's bin
//! [29] (record pointers into it are kept as bin offsets). doa2core RE.md "Session 24".

use super::chooser::{Common, Fighter};
use super::commands::{Fight, Side};
use super::ground::Ground;
use super::vmath::{cos16, sin16};
use crate::dead_or_alive::doa2;

const NONE: u16 = 0xFFFF;

/// A CPU record (0x3B8288 + 0xF8 side), the game's bytes; its pointers (+0x78..+0x94) are offsets in the bin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cpu(pub [u8; 0xF8]);

impl Default for Cpu {
    fn default() -> Cpu {
        Cpu([0; 0xF8])
    }
}

impl Cpu {
    fn h(&self, o: usize) -> u16 {
        u16::from_le_bytes([self.0[o], self.0[o + 1]])
    }
    fn set_h(&mut self, o: usize, v: u16) {
        self.0[o..o + 2].copy_from_slice(&v.to_le_bytes());
    }
    fn w(&self, o: usize) -> u32 {
        u32::from_le_bytes([self.0[o], self.0[o + 1], self.0[o + 2], self.0[o + 3]])
    }

    /// 0x20B5A8: weights at `o` (4 bytes, their sum u16 at `o` + 4) copied from `src`.
    fn copy_weights(&mut self, o: usize, src: [u8; 4]) {
        self.0[o..o + 4].copy_from_slice(&src);
        self.set_h(o + 4, src.iter().map(|&b| u16::from(b)).sum());
    }

    /// 0x20B5F0: weight `i` at `o` plus `d`, kept in 0..=255, the sum with it.
    fn add_weight(&mut self, o: usize, i: usize, d: i8) {
        let w = self.0[o + i];
        let v = i32::from(w) + i32::from(d);
        let sum = self.h(o + 4);
        if v < 0 {
            self.set_h(o + 4, sum.wrapping_sub(u16::from(w)));
            self.0[o + i] = 0;
        } else if v >= 0x100 {
            self.set_h(o + 4, sum.wrapping_add(0xFF - u16::from(w)));
            self.0[o + i] = 0xFF;
        } else {
            self.0[o + i] = v as u8;
            self.set_h(o + 4, sum.wrapping_add(d as i16 as u16));
        }
    }

    /// 0x20B658: the four weights at `o` plus `d`, each kept in 1..=255, and their sum.
    fn add_weights(&mut self, o: usize, d: [i8; 4]) {
        let mut sum = 0u16;
        for (i, d) in d.iter().enumerate() {
            let v = (i16::from(self.0[o + i]) + i16::from(*d)).clamp(1, 0xFF);
            self.0[o + i] = v as u8;
            sum = sum.wrapping_add(v as u16);
        }
        self.set_h(o + 4, sum);
    }
}

/// The CPU step of `side` this frame (0x2040C8; the input task calls it in place of the set chooser).
pub fn choose(f: &mut Fight, d: [&Fighter; 2], c: &Common, g: &Ground, side: usize) {
    let mut a = Ai { f, d, c, g, side: side & 1 };
    a.frame();
}

/// 0x203F10: the record of `side` set up afresh (the input task's resets; the CPU's start when its character changes).
pub fn reset(f: &mut Fight, d: [&Fighter; 2], c: &Common, side: usize) {
    let g = Ground::default();
    let mut a = Ai { f, d, c, g: &g, side: side & 1 };
    a.reset();
}

/// The hardest CPU, for a match of CPUs alone (OpenKumite's): the options' last difficulty, VERY HARD ([64E520] 3:
/// `standing`'s 3 - [64E520]), at the top level ([64E4D5] 7: the level tables' last, 0x80 >> level, 7 - level).
pub const HARDEST_DIFFICULTY: u8 = 3;
pub const HARDEST_LEVEL: u8 = 7;

/// The input task's choice of the CPU's parameters (0x201834): [64DCE8] a 27-byte record of the table 0x3B8AB0
/// [[64E520]] by the mode and its stage count [64E4CC] (mode 0: 0x3B8AC8), [64DBB0] / [64DB88] with it.
pub fn params(f: &mut Fight, c: &Common) {
    let n = f.e4cc;
    if f.e2e2 == 0 {
        (f.dbb0, f.dce8) = (4, 0x3B_8AC8);
        return;
    }
    let (row, b0) = match f.e2e2 {
        9 | 0xD => (n.wrapping_add(2), n),
        5 => (n % 10, n % 10),
        0xA => (n.wrapping_add(2), n.wrapping_add(2)),
        2 if n >= 5 => (n.wrapping_add(5), n),
        _ => (n, n),
    };
    let t = u32::from_le_bytes(std::array::from_fn(|i| exe(c, 0x3B_8AB0 + 4 * u32::from(f.e520) + i as u32)));
    (f.db88, f.dbb0, f.dce8) = (row, b0, t.wrapping_add(0x1B * u32::from(row)));
}

struct Ai<'a> {
    f: &'a mut Fight,
    d: [&'a Fighter; 2],
    c: &'a Common,
    g: &'a Ground,
    side: usize,
}

impl Ai<'_> {
    fn s(&self) -> Side {
        self.f.sides[self.side]
    }
    fn foe(&self) -> Side {
        self.f.sides[self.side ^ 1]
    }
    fn me(&mut self) -> &mut Side {
        &mut self.f.sides[self.side]
    }
    fn r(&mut self) -> &mut Cpu {
        &mut self.f.cpu[self.side]
    }
    fn rec(&self) -> Cpu {
        self.f.cpu[self.side]
    }
    /// byte `o` of the parameters [64DCE8] (the executable's)
    fn param(&self, o: u32) -> u8 {
        exe(self.c, self.f.dce8.wrapping_add(o))
    }
    /// byte at bin offset `at` of this side's CPU data (bin [29] on)
    fn ai(&self, at: u32) -> u8 {
        let d = self.d[self.side];
        at.checked_sub(d.ai_base).and_then(|i| d.ai.get(i as usize)).copied().unwrap_or(0)
    }
    /// the four weights at bin offset `at`
    fn ai4(&self, at: u32) -> [u8; 4] {
        std::array::from_fn(|i| self.ai(at + i as u32))
    }
    /// 0x203260: a random number below `n` (0 for 0, no draw)
    fn below(&mut self, n: u16) -> u16 {
        if n == 0 {
            0
        } else {
            (self.f.rand() as i32 % i32::from(n)) as u16
        }
    }
    /// 0x203158: whether `dist` from this side's place at way `angle` is a wall (the ground's kind 8 or more)
    fn wall_at(&self, angle: u32, dist: f32) -> bool {
        let p = self.s().pos;
        let x = p[0] + cos16(angle as i32) * dist;
        let z = p[2] - sin16(angle as i32) * dist;
        self.g.wall(x, z).kind >= 8
    }
    /// the fighters' distance [64E45C] against a double (gcc's soft compare 0x3A3DD8 of its f64)
    fn farther(&self, x: f64) -> bool {
        f64::from(self.f.e45c) > x
    }
    /// 0x209920: whether a random byte is at most `n` (never for 0)
    fn chance(&mut self, n: impl Into<u16>) -> bool {
        let n = n.into();
        n != 0 && (self.f.rand() & 0xFF) <= n
    }

    /// the u32 at bin offset `at` (the game's pointers there are bin offsets in the file)
    fn ai32(&self, at: u32) -> u32 {
        u32::from_le_bytes(self.ai4(at))
    }
    /// the u16 / u32 at bin offset `at` of side `of`'s CPU data
    fn ai16_of(&self, of: usize, at: u32) -> u16 {
        let d = self.d[of & 1];
        let b = |i: u32| (at + i).checked_sub(d.ai_base).and_then(|i| d.ai.get(i as usize)).copied().unwrap_or(0);
        u16::from_le_bytes([b(0), b(1)])
    }
    fn ai32_of(&self, of: usize, at: u32) -> u32 {
        u32::from(self.ai16_of(of, at)) | u32::from(self.ai16_of(of, at + 2)) << 16
    }

    /// 0x203F10
    fn reset(&mut self) {
        let (dbb0, first) = (self.f.dbb0, self.f.e4dc == 1);
        let r = self.r();
        r.0[0x22] = 0xFF;
        r.set_h(0, 0);
        (r.0[2], r.0[6]) = (0, 0);
        r.0[0x10..0x14].fill(0);
        r.0[0x14..0x19].fill(0);
        (r.0[0x1A], r.0[0x1C], r.0[0x20], r.0[0x24]) = (0xFF, 0, 0xFF, 0);
        if first {
            (r.0[0x28], r.0[0x26], r.0[0xF0], r.0[0x21], r.0[0x23], r.0[0x25], r.0[0x27]) = (0x7F, 0x40, dbb0 << 3, 0, 0, 0x7F, 0x7F);
        }
        r.0[0xF2..0xF6].fill(0);
        let nine = self.d[self.side].ai_nine;
        let (p78, p7c, p80, p84) = (self.ai32(nine), self.ai32(nine + 0x18), self.ai32(nine + 0x24), self.ai32(nine + 0xC));
        let (w2a, w30) = (self.ai4(p84 + 0x14), self.ai4(p84 + 0x18));
        let r = self.r();
        for (o, v) in [(0x78, p78), (0x7C, p7c), (0x80, p80), (0x84, p84)] {
            r.0[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        r.copy_weights(0x2A, w2a);
        r.copy_weights(0x30, w30);
        for (list, slot) in [(6, 0), (7, 1), (0xB, 2), (0xC, 3)] {
            self.mask(list, slot);
        }
        if self.f.e340[self.side] != 0 {
            // 0x20B8F8: both sides' foe rings emptied
            for r in &mut self.f.cpu {
                for k in 0..16 {
                    r.set_h(0xA8 + 4 * k, NONE);
                    r.0[0xAA + 4 * k] = 0;
                }
                (r.0[0xEA], r.0[0xE8]) = (0, 0);
            }
            // 0x209260
            self.r().0[0xEC..0xF0].fill(0x19);
            self.f.e340[self.side] = 0;
        }
        self.f.dbb8[self.side] = 0;
    }

    /// 0x209B80: the bits of list `list`'s 6-byte records (to one with byte 4 == 9) whose byte 5 has the level's bit
    /// (0x80 >> level), into the u32s +0x88 / +0x8C + 8 `slot`; Ryu's / Helena's records' byte 1 also asks for a human
    /// (-1: +0x62 0xFF) or not (1: +0x62 0), 0 either.
    fn mask(&mut self, list: u32, slot: usize) {
        let bit = (0x80u32 >> self.f.e4d5) as u8;
        let mut p = self.ai32(self.rec().w(0x78) + 4 * list);
        let mut m = 0u32;
        if p != 0 {
            let mut b = 1u32;
            // shortcut: at most 64 records (the game reads on to a 9; the lists end well before)
            for _ in 0..64 {
                if self.ai(p + 4) == 9 {
                    break;
                }
                if self.takes(p, bit) {
                    m |= b;
                }
                p += 6;
                b = b.wrapping_shl(1);
            }
        }
        let r = self.r();
        r.0[0x88 + 8 * slot..0x8C + 8 * slot].copy_from_slice(&m.to_le_bytes());
        r.0[0x8C + 8 * slot..0x90 + 8 * slot].copy_from_slice(&m.to_le_bytes());
    }

    /// Whether a list's 6-byte record at `p` is for this level (byte 5 has `bit`) and, for Ryu / Helena (4 / 7), byte 1
    /// asks for a human +0x62 (-1: 0xFF, 1: 0) or either (0).
    fn takes(&self, p: u32, bit: u8) -> bool {
        let s = self.s();
        self.sc8(p + 5) & bit != 0
            && (!(s.chr == 4 || s.chr == 7)
                || match self.sc8(p + 1) as i8 {
                    0 => true,
                    -1 => s.b62 == 0xFF,
                    1 => s.b62 == 0,
                    _ => false,
                })
    }

    /// 0x206590: list `k` of the record's (+0x78; 0x204098) picked from by 0x209960, as the action.
    fn pick(&mut self, k: u32) {
        let list = self.ai32(self.rec().w(0x78).wrapping_add(4 * k));
        if list != 0 {
            self.f.action = self.pick_from(list);
        }
    }

    /// 0x209960: a record of the list at `p` (to one with byte 4 == 9) at random by the weights (byte 0) of those it
    /// takes, run by 0x209FD0 (its u16 at +2, its kind byte 4); none from none.
    fn pick_from(&mut self, p: u32) -> u16 {
        let bit = (0x80u32 >> self.f.e4d5) as u8;
        let mut sum = 0u16;
        // shortcut: at most 64 records (the game reads on to a 9; the lists end well before)
        for i in 0..64 {
            let q = p + 6 * i;
            if self.sc8(q + 4) == 9 {
                break;
            }
            if self.takes(q, bit) {
                sum = sum.wrapping_add(self.sc8(q).into());
            }
        }
        if sum == 0 {
            return NONE;
        }
        let at = self.below(sum);
        let mut acc = 0u16;
        for i in 0..64 {
            let q = p + 6 * i;
            if self.sc8(q + 4) == 9 {
                break;
            }
            if self.takes(q, bit) {
                acc = acc.wrapping_add(self.sc8(q).into());
            }
            if at < acc {
                let id = u16::from_le_bytes([self.sc8(q + 2), self.sc8(q + 3)]);
                return self.run(id, self.sc8(q + 4));
            }
        }
        NONE
    }

    /// 0x209D20: 0x209960 on list `k` (0x204098) with the records also in the record's mask +0x88 + 8 `slot` (bit i
    /// for record i); the one picked leaves the mask, refilled from +0x8C when empty.
    fn pick_masked(&mut self, k: u32, slot: usize) {
        let p = self.ai32(self.rec().w(0x78).wrapping_add(4 * k));
        if p == 0 {
            return;
        }
        let (bit, o) = ((0x80u32 >> self.f.e4d5) as u8, 0x88 + 8 * slot);
        let m = self.rec().w(o);
        let mut sum = 0u16;
        // shortcut: at most 32 records (the mask's bits)
        for i in 0..32 {
            let q = p + 6 * i;
            if self.sc8(q + 4) == 9 {
                break;
            }
            if m & (1 << i) != 0 && self.takes(q, bit) {
                sum = sum.wrapping_add(self.sc8(q).into());
            }
        }
        if sum == 0 {
            return;
        }
        let at = self.below(sum);
        let mut acc = 0u16;
        for i in 0..32 {
            let q = p + 6 * i;
            if self.sc8(q + 4) == 9 {
                break;
            }
            if m & (1 << i) != 0 && self.takes(q, bit) {
                acc = acc.wrapping_add(self.sc8(q).into());
                if at < acc {
                    let a = self.run(self.sc16(q + 2), self.sc8(q + 4));
                    self.f.action = a;
                    let left = self.rec().w(o) & !(1 << i);
                    let left = if left == 0 { self.rec().w(o + 4) } else { left };
                    self.r().0[o..o + 4].copy_from_slice(&left.to_le_bytes());
                    return;
                }
            }
        }
    }

    /// 0x205620: the answer: after the foe's guard break (+0xF5, foe +0x39 2) or a hit / throw ([64DD30] 7..12 / 15 /
    /// 0xD after 0xB1) at level 3 up a push by 0x20B7D0 (the weights +0x2A 10 / 10 / -10 / -10 after 8..12 / 15) into
    /// 0x205AF8, else 0x205D58 (0xD: 0x205818); otherwise the foe's habit 0x20BC48(2) countered by 0x20BDF8, or 0x205818.
    fn answer(&mut self) {
        let (side, foe) = (self.side, self.foe());
        if self.rec().0[0xF5] == 1 && foe.b39 == 2 {
            self.r().0[0xF5] = 0;
            return self.press();
        }
        let g = self.s().gd30;
        let press = |ai: &mut Self| ai.f.e4d5 >= 3 && ai.f.e520 != 0 && ai.foe().b39 == 2;
        if (8..13).contains(&g) || g == 0xF {
            if press(self) && self.f.sides[side ^ 1].gd18 as i16 >= 5 && self.press_chance() {
                self.r().add_weights(0x2A, [10, 10, -10, -10]);
                self.press();
            } else {
                self.punish();
            }
        } else if g == 7 {
            if press(self) && self.press_chance() {
                self.press();
            } else {
                self.punish();
            }
        } else if g == 0xD && self.s().gd40 == 0xB1 {
            if press(self) && self.press_chance() {
                self.press();
            } else {
                self.weigh();
            }
        } else {
            let k = if self.rec().0[0xEA] == 0 { self.habit(2) } else { 0xFF };
            if k != 0xFF {
                self.habit_counter(k);
            } else {
                self.weigh();
            }
        }
    }

    /// 0x20BDF8: the counter to the foe's habit, its action `a` at ring index `k` (+0xA8 + 4k, its byte +0xAA b),
    /// within 1.8 ([64AA14]), by `a`'s state (0x2BDA40, table 0x6126D0): 0 0x205818; 1 list 0x1A; 2 / 3 by its attack
    /// record (+0x18 r18, +0x1A level): the foe's health below 1 - level / 8 of full: script 0x10C / 0x10D / 0x10B by
    /// level 2.. (0x612720) run at once (+0xF5 1), else by level & 3 (0x612750, to 11): list 0x2A; 0x24 / 0x25 / 0x2B by
    /// r18 0 / 1; 0x26 / 0x27 by r18 2 / 3, else action 0x6E above 0xFFF4, 0x6F; 0x28 / 0x29 by r18 4 / 5, else 0x12;
    /// 4 / 16 action 0x85 with b, 0x86; 5 / 6 list 0x2C, 0x2D with b; 13 lists 0x16 / 0x17 for 0xBD / 0xBE, else
    /// 0x205818. Then +0xEA 1. [64DDCC] k, [64DDCD] 1 meanwhile (op 6 times its action to `a`).
    fn habit_counter(&mut self, k: u8) {
        if 1.8 < self.f.e45c {
            return;
        }
        (self.f.ddcc, self.f.ddcd) = (k, 1);
        let o = 4 * usize::from(k);
        let (a, b) = (self.rec().h(0xA8 + o), self.rec().0[0xAA + o]);
        let (fs, foe) = (self.side ^ 1, self.foe());
        let modes = &self.d[if foe.b32 == 1 { fs ^ 1 } else { fs }].modes;
        match modes.get(usize::from(a)).copied().unwrap_or(0) {
            0 => self.weigh(),
            1 => self.pick(0x1A),
            2 | 3 => {
                let d = self.d[fs];
                let at = d.actions.get(usize::from(a)).map_or(0, |r| r[3] as u8);
                let (r18, level) = d.attacks.get(usize::from(at)).map_or((0, 0), |t| (t.hold as u16, t.level));
                let health = f64::from(f32::from(foe.health) / f32::from(foe.e4e8));
                if health < 1.0 - f64::from(f32::from(self.f.e4d5) * 0.125) {
                    self.script(match level.wrapping_sub(2) {
                        v @ 0..=9 if v & 3 == 0 => 0x10C,
                        v @ 0..=9 if v & 3 == 1 => 0x10D,
                        _ => 0x10B,
                    });
                    self.r().0[0x10..0x14].fill(0);
                    self.decide();
                    self.r().0[0xF5] = 1;
                } else if level < 12 {
                    match level & 3 {
                        0 => self.pick(0x2A),
                        1 => self.pick(match r18 {
                            0 => 0x24,
                            1 => 0x25,
                            _ => 0x2B,
                        }),
                        2 => match r18 {
                            2 => self.pick(0x26),
                            3 => self.pick(0x27),
                            _ => self.f.action = if r18 > 0xFFF4 { 0x6E } else { 0x6F },
                        },
                        _ => self.pick(match r18 {
                            4 => 0x28,
                            5 => 0x29,
                            _ => 0x12,
                        }),
                    }
                }
            }
            4 | 16 => self.f.action = if b != 0 { 0x85 } else { 0x86 },
            5 | 6 => self.pick(if b == 0 { 0x2C } else { 0x2D }),
            13 if a == 0xBD => self.pick(0x16),
            13 if a == 0xBE => self.pick(0x17),
            13 => self.weigh(),
            _ => {}
        }
        self.r().0[0xEA] = 1;
        self.f.ddcd = 0;
    }

    /// 0x205D58: the punish: the foe's habit 0x20BC48(2) countered (0x20BDF8), else rec +0x1A = 1 and the kind +0x1B
    /// by chance params [0xB] + params [0xC] / 32 x the foe's frames past 10 (to 32) from its move (0x20B510), else
    /// from the hits taken and the +0x30 weights (0x20B230): 0 / 1 within 1.8 the lists 0xD..0x12 by the foe's throw
    /// +0x58 and the marks +0x20..+0x28; 2 / 3 within 1.8 lists 0x16 / 0x17, 0x18 / 0x19 by the foe's +0x34.
    fn punish(&mut self) {
        let k = if self.rec().0[0xEA] == 0 { self.habit(2) } else { 0xFF };
        if k != 0xFF {
            self.habit_counter(k);
            return;
        }
        self.r().0[0x1A] = 1;
        let n = (self.foe().g48 as i16).wrapping_sub(10).clamp(0, 0x20) as u16;
        let p = u16::from(self.param(0xB)).wrapping_add(u16::from(self.param(0xC) >> 5).wrapping_mul(n)).min(0xFF);
        let mut kind = 0xFF;
        if self.chance(p) {
            kind = self.foe_kind();
            self.r().0[0x1B] = kind;
        }
        if kind == 0xFF {
            kind = self.hit_kind();
            self.r().0[0x1B] = kind;
        }
        let (foe, rec) = (self.foe(), self.rec().0);
        match kind {
            0 if self.f.e45c < 1.8 => {
                let mark = (rec[0x20] == 0 && self.chance(rec[0x21])) || (rec[0x22] == 0 && self.chance(rec[0x23]));
                if mark && (2..4).contains(&foe.b58) {
                    let k = if self.chance(rec[0x27]) { 0xE } else { 0xF };
                    return self.pick(k);
                }
                self.pick(if foe.b58 == 3 { 0xF } else { 0xD });
                if self.foe().b4e == 0 && self.f.action == 2 && mark {
                    self.f.action = 0xC;
                }
            }
            1 if self.f.e45c < 1.8 => {
                let mark = (rec[0x20] == 1 && self.chance(rec[0x21])) || (rec[0x22] == 1 && self.chance(rec[0x23]));
                if mark && (4..6).contains(&foe.b58) {
                    let k = if self.chance(rec[0x28]) { 0x10 } else { 0x11 };
                    return self.pick(k);
                }
                self.pick(0x12);
            }
            2 => {
                let me = self.s();
                if me.b4b == 0 && me.b36 == 0 && self.f.e45c < 1.8 && me.gcb0 == 0 {
                    self.pick(if foe.b34 != 0 { 0x17 } else { 0x16 });
                }
            }
            3 if self.f.e45c < 1.8 => self.pick(if foe.b34 != 0 { 0x19 } else { 0x18 }),
            _ => {}
        }
    }

    /// 0x20B510: the foe's move: 0 / 1 a side step or attack (+0x4E 3: 1; not guarding with nothing queued), 2 state
    /// 0x10, 3 state 5 but not on 0x6A..0x75, else 0xFF.
    fn foe_kind(&self) -> u8 {
        let foe = self.foe();
        match foe.state {
            2 | 3 if !(foe.b39 == 2 && foe.next == NONE) => u8::from(foe.b4e == 3),
            0x10 => 2,
            5 if !(0x6A..0x76).contains(&foe.action) => 3,
            _ => 0xFF,
        }
    }

    /// 0x20B230: the kind of the hits taken (+0x20 by chance +0x21, then +0x22 by chance +0x23) while the foe is
    /// open to it (0x20B3F0), else by the weights +0x30 (0x20B728).
    fn hit_kind(&mut self) -> u8 {
        for o in [0x20, 0x22] {
            let (k, n) = (self.rec().0[o], self.rec().0[o + 1]);
            if ((self.f.rand() & 0xFF) as u8) < n && self.open_to(k) {
                return k;
            }
        }
        self.three_ways_at(0x30)
    }

    /// 0x20B3F0: whether the foe is open to kind `k`: 0 / 1 in a side step or attack (state 2 / 3, not guarding with
    /// nothing queued) high / low (+0x4E 3), 2 in state 0x10, 3 in state 5 not guarding.
    fn open_to(&self, k: u8) -> bool {
        let foe = self.foe();
        let moving = (2..4).contains(&foe.state) && !(foe.b39 == 2 && foe.next == NONE);
        match k {
            0 => moving && foe.b4e != 3,
            1 => moving && foe.b4e == 3,
            2 => foe.state == 0x10,
            3 => foe.state == 5 && foe.b39 != 2,
            _ => false,
        }
    }

    /// 0x20AF38 (back in state 0): the think timer rec +0: 0 with +0xF1 (and +0x1C = 1); after +0x17 params [2] + a
    /// random number below params [3] (0 after a hit or throw); after a hit / throw ([64DD30] 7..0xC, 0xF) 0 by the
    /// foe's habit (after 0xA) or the marks +0x20..+0x23 (0x20B3F0), else 7 - level (0 from level 3 with [64E520]);
    /// after an attack the habit or 0xB1 0; else params [0] + below params [1]. Doubled in story's first fights
    /// at EASY / NORMAL with the foe below a quarter of its health.
    fn settle(&mut self) {
        let g = self.s().gd30;
        let hit = (7..13).contains(&g) || g == 0xF;
        let t = if self.rec().0[0xF1] as i8 != 0 {
            self.r().0[0x1C] = 1;
            0
        } else if self.rec().0[0x17] == 1 {
            let v = self.below(self.param(3).into());
            let t = u16::from(self.param(2)).wrapping_add(v);
            if hit {
                0
            } else {
                t
            }
        } else if hit {
            let at_once = (g == 0xA && self.habit(3) != 0xFF)
                || (self.chance(self.rec().0[0x21]) && self.open_to(self.rec().0[0x20]))
                || (self.chance(self.rec().0[0x23]) && self.open_to(self.rec().0[0x22]))
                || (self.f.e4d5 >= 3 && self.f.e520 != 0);
            if at_once {
                0
            } else {
                7u16.wrapping_sub(self.f.e4d5.into())
            }
        } else if g == 0xD && ((attack(self.s().gd40) && self.habit(3) != 0xFF) || self.s().gd40 == 0xB1) {
            0
        } else {
            let v = self.below(self.param(1).into());
            u16::from(self.param(0)).wrapping_add(v)
        };
        self.r().set_h(0, t);
        let foe = self.foe();
        if self.f.e2e2 == 2 && self.f.e4cc < 2 && self.f.e520 < 2 && foe.health < foe.e4e8 >> 2 {
            let t = self.rec().h(0) << 1;
            self.r().set_h(0, t);
        }
    }

    /// 0x205318 (state 0 with rec +0x1C): the follow-up: the foe in the air (9) 0x2060F8, down (0xC) 0x2062A8 and the
    /// weights +0x2A afresh; attacking or side stepping the weights afresh; with +0x1E 1 0x205818; else against a
    /// move (not 3 / 0x10) 0x205818 at chance params [7], or 0x205D58. Then +0x1C = 0 (not after 0x205818), +0xF1 = 0.
    fn follow_up(&mut self) {
        let foe = self.foe();
        let p84 = self.rec().w(0x84);
        let mut weighed = false;
        if foe.state == 9 {
            self.juggle();
        } else if foe.state == 0xC {
            self.on_the_floor();
            let w = self.ai4(p84 + 0x14);
            self.r().copy_weights(0x2A, w);
        } else if attack(foe.action) || side_step(foe.action) {
            let w = self.ai4(p84 + 0x14);
            self.r().copy_weights(0x2A, w);
        } else if self.rec().0[0x1E] == 1 {
            self.weigh();
            weighed = true;
        } else if ((2..4).contains(&foe.state) || foe.state == 5 || foe.state == 0x10) && !(foe.b39 == 2 && foe.next == NONE) {
            self.punish();
        } else if foe.action != 3 && foe.action != 0x10 && self.chance(self.param(7)) {
            self.weigh();
            weighed = true;
        } else {
            self.punish();
        }
        if !weighed {
            self.r().0[0x1C] = 0;
        }
        self.r().0[0xF1] = 0;
    }

    /// 0x2060F8 (the foe in the air, state 9) within 2.0: on its way down (+0x4B 0) 0x205818; below 2.5 over the
    /// ground (0x305668) after a launch (+0x46 3) at chance params [0x14] or with +0xF1 the juggles 0x1B / 0x1C by
    /// the heights at +0x84 + 0xC / + 0x10, else 0x1D on a foe with 31 health up (not at the chance: the think
    /// timer afresh); other hits only with +0xF1.
    fn juggle(&mut self) {
        let foe = self.foe();
        let h = self.g.height(foe.pos[0], foe.pos[2]);
        if !(self.f.e45c < 2.0) {
            return;
        }
        if foe.b4b == 0 {
            return self.weigh();
        }
        let y = foe.pos[1];
        if !(y < h + 2.5) {
            return;
        }
        let p84 = self.rec().w(0x84);
        let (h0, h1) = (h + f32::from_le_bytes(self.ai4(p84 + 0xC)), h + f32::from_le_bytes(self.ai4(p84 + 0x10)));
        if foe.b46 == 3 {
            if self.chance(self.param(0x14)) || self.rec().0[0xF1] as i8 != 0 {
                if h0 <= y {
                    self.pick(0x1B);
                } else if h1 <= y {
                    self.pick(0x1C);
                } else if foe.health >= 0x1F {
                    self.pick(0x1D);
                }
            } else {
                self.retime();
            }
        } else if self.rec().0[0xF1] as i8 != 0 {
            if h0 <= y {
                self.pick(0x1B);
            } else if h1 <= y {
                self.pick(0x1C);
            }
        }
    }

    /// 0x2062A8 (the foe down, state 0xC): within 2.8 once (+0x15) against a foe on the floor (+0x4A 1) with 31
    /// health up, at chance params [0x15] (Tengu always) the down attack of list 0x20 (within 1.8) / 0x21 whose
    /// frames are below the foe's down timer / 4 + 20 + a random number below 2 x (7 - level); then, with the
    /// foe down 60 frames past its 180 ([64DC00]), within 1.8 a human-like side ahead on health the character's
    /// 0x3B7EA0 action.
    fn on_the_floor(&mut self) {
        let foe = self.foe();
        if self.f.e45c <= 2.8 && foe.b4a == 1 && foe.health >= 0x1F && self.rec().0[0x15] == 0 {
            let go = self.s().chr == 0x11 || self.chance(self.param(0x15));
            if go {
                let k = if self.f.e45c <= 1.8 { 0x20 } else { 0x21 };
                let list = self.ai32(self.rec().w(0x78).wrapping_add(4 * k));
                let r = self.below((7u16.wrapping_sub(self.f.e4d5.into()) << 1) & 0xFFFE) as i16;
                let t = i32::from((foe.gcb8 >> 2).wrapping_add(r).wrapping_add(0x14));
                // shortcut: at most 64 entries (the game reads on to one below the frames; the lists end with 0)
                if list != 0
                    && let Some(i) = (0..64).find(|&i| i32::from(self.ai16_of(self.side, list + 4 * i)) < t)
                {
                    self.f.action = self.ai16_of(self.side, list + 4 * i + 2);
                }
                self.r().0[0x15] = 1;
            }
        }
        let (me, foe) = (self.s(), self.foe());
        if 0xB4 - foe.gc00 >= 0x79 && self.f.e45c <= 1.8 && me.b62 == 0xFF && me.ga0 == 0 && me.health < foe.health {
            self.f.action = exe16(self.c, 0x3B_7EA0 + 2 * u32::from(me.chr));
        }
    }

    /// 0x20B7D0: against a foe guarding (+0x39 2, nothing queued) a chance by its guarded hits [64DD18] (table 0x612640)
    fn press_chance(&mut self) -> bool {
        const T: [u16; 30] = [0, 0, 16, 32, 48, 64, 80, 96, 112, 128, 64, 48, 32, 16, 16, 8, 8, 16, 32, 48, 64, 80, 96, 128, 160, 192, 208, 224, 240, 256];
        let foe = self.foe();
        if foe.b39 != 2 || foe.next != NONE {
            return false;
        }
        let n = self.f.sides[self.side ^ 1].gd18;
        let t = T[if n < 0x1E { usize::from(n as u8) } else { 0x1D }];
        (self.f.rand() & 0xFF) < t
    }

    /// 0x20BC48: the foe's habit: in its action ring (+0xA8, 16 x 4 bytes, newest at +0xE8 - 1) the entries after
    /// earlier runs of `n` actions equal to its newest ones (up to 8, not empty); one of them at random, else 0xFF.
    /// Not in story's first two fights at EASY / NORMAL with the foe below half its health.
    fn habit(&mut self, n: u8) -> u8 {
        let foe = self.f.sides[self.side ^ 1];
        if self.f.e2e2 == 2 && self.f.e4cc < 2 && self.f.e520 < 2 && (i32::from(foe.health) * 2) < i32::from(foe.e4e8) {
            return 0xFF;
        }
        let r = self.rec();
        let at = |i: usize| r.h(0xA8 + 4 * (i & 15));
        let newest = usize::from(r.0[0xE8]).wrapping_sub(1) & 15;
        if at(newest) == NONE {
            return 0xFF;
        }
        let mut found = Vec::new();
        let mut a3 = newest.wrapping_sub(1) & 15;
        while a3 != newest && found.len() < 8 {
            if at(a3) == at(newest) {
                let (mut k, mut t0, mut a2) = (0i32, newest, a3);
                loop {
                    k += 1;
                    a2 = a2.wrapping_sub(1) & 15;
                    t0 = t0.wrapping_sub(1) & 15;
                    if k >= i32::from(n) {
                        let next = (a3 + 1) & 15;
                        if at(next) != NONE {
                            found.push(next as u8);
                        }
                        break;
                    }
                    if at(t0) != at(a2) {
                        break;
                    }
                }
            }
            a3 = a3.wrapping_sub(1) & 15;
        }
        if found.is_empty() {
            return 0xFF;
        }
        let i = self.below(found.len() as u16);
        found[usize::from(i)]
    }

    /// 0x205AF8: the push: its kind by the weights +0x2A (0x20B728 with the foe's [64DD18] at 0xC up, else 0x20B790)
    /// into +0x1B: 0 / 1 lists 0..2 / 3..5 by the distance bands at +0x84, 2 / 3 within 1.8 of a foe open to it
    /// (0x20B8D8) lists 9 / 0xA by its +0x34 (8 with this side's [64DCB0]) or the masked 0xB / 0xC.
    fn press(&mut self) {
        let (side, foe) = (self.side, self.foe());
        self.r().0[0x1A] = 0;
        let k = if self.f.sides[side ^ 1].gd18 as i16 >= 0xC { self.three_ways() } else { self.two_ways() };
        self.r().0[0x1B] = k;
        let (d, open) = (self.f.e45c, foe.b4b == 0 && foe.b36 == 0);
        match k {
            0 | 1 => {
                let p = self.rec().w(0x84);
                if let Some(i) = (0..3).find(|&i| d <= f32::from_le_bytes(self.ai4(p + 4 * i))) {
                    self.pick(3 * u32::from(k) + i);
                }
            }
            2 if open && d < 1.8 => self.pick(if self.f.sides[side].gcb0 != 0 {
                8
            } else if foe.b34 != 0 {
                0xA
            } else {
                9
            }),
            3 if open && d < 1.8 => {
                if foe.b34 != 0 {
                    self.pick_masked(0xC, 3);
                } else {
                    self.pick_masked(0xB, 2);
                }
            }
            _ => {}
        }
    }

    /// 0x205818: the answer's kind by the weights +0x2A (0x20B728; 0x20B790 against a foe in state 8; again while
    /// [64DBB8] says 1 and it is 1) into +0x1B: 0 / 1 lists 0..2 / 3..5 by the distance bands at +0x84 (f32s; [64DBB8]
    /// 0 / 1), 2 / 3 within 1.8 of a foe open to it (0x20B8D8) the masked lists 6 / 7 or 0xB / 0xC by its +0x34 (list 8
    /// with [64DCB0] of the foe).
    fn weigh(&mut self) {
        let (side, foe) = (self.side, self.foe());
        self.r().0[0x1A] = 0;
        let k = if foe.state == 8 {
            self.two_ways()
        } else if self.f.dbb8[side] == 1 {
            let mut k = self.three_ways();
            while k == 1 {
                k = self.three_ways();
            }
            k
        } else {
            self.three_ways()
        };
        self.r().0[0x1B] = k;
        let open = foe.b4b == 0 && foe.b36 == 0;
        match k {
            0 | 1 => {
                self.f.dbb8[side] = k;
                let p = self.rec().w(0x84);
                let d = self.f.e45c;
                for i in 0..3 {
                    if d <= f32::from_le_bytes(self.ai4(p + 4 * i)) {
                        return self.pick(3 * u32::from(k) + i);
                    }
                }
            }
            2 if open && self.f.e45c < 1.8 => {
                self.f.dbb8[side] = 2;
                if self.f.sides[side ^ 1].gcb0 != 0 {
                    self.pick(8);
                } else if foe.b34 != 0 {
                    self.pick_masked(7, 1);
                } else {
                    self.pick_masked(6, 0);
                }
            }
            3 if open && self.f.e45c < 1.8 => {
                if foe.b34 != 0 {
                    self.pick_masked(0xC, 3);
                } else {
                    self.pick_masked(0xB, 2);
                }
            }
            _ => {}
        }
    }

    /// 0x20B728: of the weights +0x2A (u16 sum at +0x2E) 0 for a random number up to the first, else 1 up to the
    /// second, else 2
    fn three_ways(&mut self) -> u8 {
        self.three_ways_at(0x2A)
    }

    /// 0x20B728 on the weights at `o` (their u16 sum at `o` + 4)
    fn three_ways_at(&mut self, o: usize) -> u8 {
        let (w0, w1, sum) = (u16::from(self.rec().0[o]), u16::from(self.rec().0[o + 1]), self.rec().h(o + 4));
        let r = self.below(sum);
        if r <= w0 && w0 != 0 {
            0
        } else if w0 + w1 < r || w1 == 0 {
            2
        } else {
            1
        }
    }

    /// 0x20B790: 1 for a random number below the first two weights' sum at or past the first, else 0
    fn two_ways(&mut self) -> u8 {
        let (w0, w1) = (u16::from(self.rec().0[0x2A]), u16::from(self.rec().0[0x2B]));
        u8::from(self.below(w0 + w1) >= w0)
    }

    /// 0x209FD0: a picked record of kind `kind`: 0 the action `id`, 1 it if facing away ([64DCA0] 1), 2 if in state
    /// 1, 4 if the foe's +0x4A is 1, 3 it plus the character's 0x3B7E68, 5 the script `id` (0x2069D0) run now by
    /// the decision 0x206A30.
    fn run(&mut self, id: u16, kind: u8) -> u16 {
        let s = self.s();
        match kind {
            0 => id,
            1 if s.ga0 == 1 => id,
            2 if s.state == 1 => id,
            3 => {
                // shortcut: the tag battles' turns ([64E54D] 9, modes 0xD / 0xF: 0x2C38C8 / 0x2C38A8 / 0x2C3888 by
                // 0x3B7F48 / 0x3B7F10 / 0x3B7ED8) are not ported; port with tag
                id.wrapping_add(exe16(self.c, 0x3B_7E68 + 2 * u32::from(s.chr)))
            }
            4 if self.foe().b4a == 1 => id,
            5 => {
                self.script(id);
                self.r().0[0x10..0x14].fill(0);
                self.decide();
                self.f.action
            }
            _ => NONE,
        }
    }

    /// 0x206A30: the decision: the script at rec +0xC (u16 opcodes and their u16, 4 bytes) run while rec +6 is 1 until
    /// an opcode yields: 0 / 1 an action if facing ([64DCA0] 0 / 1; else the script ends), 2 / 3 an action in a guard /
    /// state 1, 4 an action, 5 the character's 0x3B7E68 plus it, 8 / 0x2A / 0x2B / 0x2C / 9 / 0xA / 0xD..0xF / 0xB / 0xC wait (frames, a random
    /// number, scaled by 7 - level / 16 (9 / 0xA as 0x2B / 0x2C); the last three step toward the foe 0x20A198), 0x22 back from a call (+0x10),
    /// 0x4E a random jump, 0x53 as 2 on a guard (+0x39 2), 0x12 a wait on [64DC48], 0x10 / 0x11 waits on the foe, 0x43 a switch on the action, 0x19 another script, 0x21 a call of one, 0x1E a list's action, 6 an action timed to the foe's move. Actions and waits only when free (0x203020).
    fn decide(&mut self) {
        // shortcut: at most 64 opcodes a frame (the game runs on until one yields)
        for _ in 0..64 {
            if self.rec().0[6] != 1 {
                return;
            }
            let pc = self.rec().w(0xC);
            let (op, arg) = (self.sc16(pc), self.sc16(pc + 2));
            let (s, free) = (self.s(), self.free());
            match op {
                0 | 1 => {
                    if free {
                        if s.ga0 == op as u8 {
                            self.take(arg, pc);
                        } else {
                            self.r().0[6] = 0;
                        }
                    }
                }
                2 | 3 => {
                    let ok = if op == 2 { ((2..7).contains(&s.state) || s.state == 0xD) && s.next == NONE && (s.gc40 == 1 || s.gc38 == 1) } else { s.state == 1 };
                    if ok {
                        self.take(arg, pc);
                    }
                    if s.state == 0 {
                        self.r().0[6] = 0;
                    }
                }
                // 0x207B60: waits until [64DC48] reaches `arg`
                0x12 => {
                    if s.g48 >= arg {
                        self.set_pc(pc + 4);
                        continue;
                    }
                }
                // 0x207F44: as 2 but only with +0x39 2 (else it waits); first, nothing queued and +0x3D 1 end the script
                0x53 => {
                    if s.next == NONE && s.b3d == 1 {
                        self.r().0[6] = 0;
                    }
                    if s.b39 == 2 {
                        if ((2..7).contains(&s.state) || s.state == 0xD) && s.next == NONE && (s.gc40 == 1 || s.gc38 == 1) {
                            self.take(arg, pc);
                        }
                        if s.state == 0 {
                            self.r().0[6] = 0;
                        }
                    }
                }
                4 => self.take(arg, pc),
                5 => {
                    if free && self.foe().state != 8 {
                        // shortcut: the tag battles' turns ([64E54D] 9, modes 0xD / 0xF) are not ported; port with tag
                        self.f.action = arg.wrapping_add(exe16(self.c, 0x3B_7E68 + 2 * u32::from(s.chr)));
                    } else {
                        self.r().0[6] = 0;
                    }
                    self.set_pc(pc + 4);
                }
                8 | 9 | 0xA | 0xD | 0xE | 0xF | 0x2A | 0x2B | 0x2C => {
                    // 0x207920: 0xD / 0xE / 0xF wait as 8 / 9 / 0xA also when not free, holding the action [64DD48]
                    let hold = (0xD..=0xF).contains(&op);
                    if hold {
                        self.f.action = s.gd48;
                    }
                    if free || hold {
                        if self.rec().h(8) == 0 {
                            let t = match op {
                                9 | 0xE | 0x2B => self.below(arg),
                                0xA | 0xF | 0x2C => ((i32::from(arg) * (7 - i32::from(self.f.e4d5))) >> 4) as u16,
                                _ => arg,
                            };
                            self.r().set_h(8, t);
                        }
                        self.count_down();
                    }
                    if matches!(op, 0x2A..=0x2C) && self.s().ga0 == 0 {
                        self.close_in();
                    }
                }
                // 0x20776C: a wait of `arg` frames counted only while the foe's hit frame ([64DC40] 1, this side
                // not queued, +0x3B 2) or its hold window ([64DC38] 1, [64DD80] 0) is on; ends the script in state 0.
                // 0x20782C: 0xC the same with a random number below `arg` (0x203260), its first count also in the
                // hold window ([64DC38] 1 with +0x3B 2)
                0xB | 0xC => {
                    if self.rec().h(8) == 0 {
                        let t = if op == 0xC { self.below(arg) } else { arg };
                        self.r().set_h(8, t);
                        if t == 0 {
                            self.set_pc(pc + 4);
                            continue;
                        }
                    }
                    if (s.gc40 == 1 || (op == 0xC && s.gc38 == 1)) && s.next == NONE && s.b3b == 2 {
                        self.count_down();
                    }
                    let s = self.s();
                    if s.gc38 == 1 && s.next == NONE && s.gd80 == 0 {
                        self.count_down();
                    }
                    if self.s().state == 0 {
                        self.r().0[6] = 0;
                    }
                }
                0x22 => {
                    let back = self.rec().w(0x10);
                    if back == 0 {
                        self.r().0[6] = 0;
                    } else {
                        self.set_pc(back);
                        self.r().0[0x10..0x14].fill(0);
                        continue;
                    }
                }
                0x4E => {
                    let p = pc + 4 + 4 * u32::from(self.below(arg));
                    let to = p.wrapping_add(4 * u32::from(self.sc16(p + 2)));
                    self.set_pc(to);
                    continue;
                }
                // 0x207D20: once a frame ([64DCF4]), when free, an action of the record's list +0x7C (0x209960)
                0x1E => {
                    if self.f.dcf4 != 0 {
                        self.f.action = NONE;
                        self.set_pc(pc + 4);
                    } else {
                        if free {
                            let list = self.ai32(self.rec().w(0x7C).wrapping_add(4 * u32::from(arg)));
                            self.f.action = self.pick_from(list);
                            if self.rec().w(0xC) == pc {
                                self.set_pc(pc + 4);
                            }
                        }
                        self.f.dcf4 = 1;
                    }
                }
                // 0x207268: action `arg` when the wait +8 runs down to 1; in 0x20BDF8 ([64DDCD]) an action 0x6A..0x75
                // waits for the countered move's frames (0x2C0438 [64E510]) - 12, less the foe's [64DC48] when it is in
                // state 2 / 3 on that move, plus its [64DD18] when on the ring's one before it and +0x39 2. On 1 out of
                // state 6, 0xD with 0xB1 (or Kasumi's 0x18B): the script on; 5: waits; else it ends.
                6 => {
                    let ready = free || (s.state == 8 && s.g48 >= 8);
                    if ready && self.rec().h(8) == 0 {
                        if self.f.ddcd == 1 && (0x6A..0x76).contains(&arg) {
                            let at = self.rec().h(0xA8 + 4 * usize::from(self.f.ddcc));
                            let fs = self.side ^ 1;
                            let fr = self.d[fs].frames.get(usize::from(at)).copied().unwrap_or_default();
                            self.f.e51[..4].copy_from_slice(&fr[..4]);
                            let mut t = fr[0].wrapping_sub(0xC);
                            let foe = self.foe();
                            if matches!(foe.state, 2 | 3) {
                                if foe.action == at && foe.b39 != 2 {
                                    t = t.wrapping_sub(foe.g48);
                                } else if foe.action == self.rec().h(0xA8 + 4 * usize::from(self.f.ddcc.wrapping_sub(1) & 0xF)) && foe.b39 == 2 {
                                    t = t.wrapping_add(foe.gd18);
                                }
                            }
                            self.r().set_h(8, t);
                            if t as i16 >= 2 {
                                return;
                            }
                        }
                        self.f.action = arg;
                        self.r().set_h(8, 1);
                    } else if self.rec().h(8) as i16 >= 2 {
                        let t = self.rec().h(8).wrapping_sub(1);
                        self.r().set_h(8, t);
                        if t as i16 == 1 {
                            self.f.action = arg;
                            self.r().set_h(8, 1);
                        }
                    } else if self.rec().h(8) as i16 == 1 {
                        if s.state == 6 || (s.state == 0xD && (s.action == 0xB1 || (s.chr == 5 && s.action == 0x18B))) {
                            self.r().set_h(8, 0);
                            self.set_pc(pc + 4);
                        } else if s.state != 5 {
                            self.r().0[6] = 0;
                        }
                    }
                }
                // 0x2083C8: script `arg` started; it runs on
                0x19 => {
                    self.script(arg);
                    continue;
                }
                // 0x2084E4: a call: back to the next opcode (+0x10) at 0x22
                0x21 => {
                    self.script(arg);
                    self.r().0[0x10..0x14].copy_from_slice(&(pc + 4).to_le_bytes());
                    continue;
                }
                // 0x2079AC / 0x2079E8: 0x10 waits for the foe's state `arg`, 0x11 out of the foe's moves (state 2 / 3 /
                // 5 / 0x10 but on its last frames, +0x39 2 with nothing queued), holding the action [64DD48]; one a frame
                0x10 | 0x11 => {
                    let foe = self.foe();
                    let wait = if op == 0x10 { u16::from(foe.state) != arg } else { matches!(foe.state, 2 | 3 | 5 | 0x10) && (foe.b39 != 2 || foe.next != NONE) };
                    if wait {
                        self.f.action = s.gd48;
                    } else {
                        self.set_pc(pc + 4);
                    }
                }
                // 0x2086FC: a switch on this side's action: `arg` entries (action, opcodes on) after it, +8 1 once
                // looked; then while the action is the one before [64DD40] (or +8 past 1) it waits for the down timer
                // [64DCB8] at 0x3D and no action to end the script; a second look with no match ends it; one a frame
                0x43 => {
                    let t = self.rec().h(8);
                    if t > 1 || (t == 1 && s.action == s.gd40) {
                        if s.gcb8 as u16 >= 0x3D && s.action == 0 {
                            self.r().0[6] = 0;
                        }
                    } else {
                        if let Some(e) = (0..u32::from(arg)).map(|i| pc + 4 + 4 * i).find(|&e| self.sc16(e) == s.action) {
                            self.r().set_h(8, 0);
                            self.set_pc(e + 4 * u32::from(self.sc16(e + 2)));
                        }
                        if self.rec().h(8) == 1 {
                            self.r().0[6] = 0;
                        } else {
                            self.r().set_h(8, 1);
                        }
                    }
                }
                // 0x207E30: 0x15 / 0x16 wait for this side's +0x3D 1 with nothing queued (state 0 ends the script)
                0x15 | 0x16 => {
                    if s.state == 0 {
                        self.r().0[6] = 0;
                    }
                    if s.next == NONE && s.b3d == 1 {
                        self.set_pc(pc + 4);
                        continue;
                    }
                }
                // 0x208134: 0x1A / 0x1B start the script `arg` (0x2069D0) once this side's +0x3D is 1 with nothing
                // queued; in state 0 the opcode then in hand is passed (+4) and the script runs on, else it waits.
                // The game reads +0x3D at me + 0x68 side: side 1's is [48C41D], a byte of a 1.0f (0) in a fight
                0x1A | 0x1B => {
                    if s.next == NONE && self.side == 0 && s.b3d == 1 {
                        self.script(arg);
                    }
                    if self.s().state == 0 {
                        let pc = self.rec().w(0xC);
                        self.set_pc(pc + 4);
                        continue;
                    }
                }
                // shortcut: the other opcodes are not ported yet; the script waits on them
                _ => {}
            }
            return;
        }
    }

    /// 0x203020: whether this side is free to act (state 0, or 7 / 9 with +0x48 1)
    /// 0x208CB8: the wait rec +8 counted down; at 0 the script goes on
    fn count_down(&mut self) {
        let t = self.rec().h(8).wrapping_sub(1);
        self.r().set_h(8, t);
        if t as i16 <= 0 {
            self.r().set_h(8, 0);
            let pc = self.rec().w(0xC);
            self.set_pc(pc + 4);
        }
    }

    fn free(&self) -> bool {
        let s = self.s();
        s.state == 0 || ((s.state == 7 || s.state == 9) && s.b48 == 1)
    }

    /// an opcode's action taken and the script on
    fn take(&mut self, a: u16, pc: u32) {
        self.f.action = a;
        self.set_pc(pc + 4);
    }

    fn set_pc(&mut self, pc: u32) {
        self.r().0[0xC..0x10].copy_from_slice(&pc.to_le_bytes());
    }

    /// the u16 at a script address: the executable's (0x3B7AE8..) or a bin offset
    fn sc16(&self, at: u32) -> u16 {
        u16::from_le_bytes([self.sc8(at), self.sc8(at + 1)])
    }

    /// a byte of a list or script: the executable's (0x3B7AE8..) or at a bin offset
    fn sc8(&self, at: u32) -> u8 {
        if at >= 0x10_0000 {
            exe(self.c, at)
        } else {
            self.ai(at)
        }
    }

    /// 0x2069D0: script `id` started (rec +6 = 1, +8 = 0, +0xC its address: the executable's 0x3B7C58 table from
    /// 0xFC, else the record's list +0x80).
    fn script(&mut self, id: u16) {
        let at = if id >= 0xFC { exe32(self.c, 0x3B_7C58 + 4 * u32::from(id - 0xFC)) } else { self.ai32(self.rec().w(0x80).wrapping_add(4 * u32::from(id))) };
        let r = self.r();
        r.0[6] = 1;
        r.set_h(8, 0);
        r.0[0xC..0x10].copy_from_slice(&at.to_le_bytes());
        (r.0[0xF3], r.0[0xF2]) = (0, 0);
    }

    /// 0x205178 (state 0, the timer out): the step by the foe's state: its side step or attack 0x206498, its stance
    /// (state 1, +0x42 1 / 2) within 1.8 [64A980] a pick from list 0x1A / 0xD by +0x26, else 0x205620 / 0x205818 /
    /// 0x2060F8 / 0x2062A8 / 0x205D58.
    fn by_foe(&mut self) {
        let foe = self.foe();
        match foe.state {
            2 | 3 | 5 | 16 => {
                if side_step(foe.action) {
                    self.counter();
                } else if (foe.b39 == 2 && foe.next == NONE) || (0x6A..0x76).contains(&foe.action) {
                    self.answer();
                } else {
                    self.punish();
                }
            }
            1 => {
                if (1..3).contains(&foe.b42) {
                    if self.f.e45c < 1.8 {
                        let r = self.f.rand() & 0xFF;
                        self.pick(if u16::from(self.rec().0[0x26]) < r { 0x1A } else { 0xD });
                    }
                } else {
                    self.answer();
                }
            }
            13 if attack(foe.action) => self.counter(),
            8 => self.weigh(),
            0 | 7 | 11 | 13 | 14 => self.answer(),
            9 => self.juggle(),
            12 => self.on_the_floor(),
            _ => {}
        }
    }

    /// 0x206498: against the foe's side step / attack (state 2 / 3, +0x39 not 2) within 2.3 [64A9B4], +0x14 0 and no
    /// +0x62: a pick from the executable's lists 0x3B7E40 [4 / 5] (facing) or [6 / 7] by +0x25.
    fn counter(&mut self) {
        let (me, foe) = (self.s(), self.foe());
        if !(self.f.e45c < 2.3 && self.rec().0[0x14] == 0 && me.b62 == 0xFF && (2..4).contains(&foe.state) && foe.b39 != 2) {
            return;
        }
        let k = if me.ga0 == 0 { 4 } else { 6 };
        let r = self.f.rand() & 0xFF;
        let k = if u16::from(self.rec().0[0x25]) < r { k + 1 } else { k };
        // 0x2065C8
        let list = exe32(self.c, 0x3B_7E40 + 4 * k);
        if list != 0 {
            self.f.action = self.pick_from(list);
        }
    }

    /// 0x205468 (state 0 facing away, the timer out): within 1.8 [64A984] of the foe a pick from list 0x1E / 0x1F
    /// by its state (on its own the turn 0x12 by chance params [6]); farther the turn by chance (Bass 0xD 0xE2, Ryu 7
    /// 0xEC / 0xED by +0x62).
    fn facing_away(&mut self) {
        let (me, foe) = (self.s(), self.foe());
        if self.f.e45c <= 1.8 {
            match foe.state {
                7..=11 | 14 => self.pick(0x1E),
                2 | 3 | 5 | 16 => {
                    if foe.b39 == 2 && foe.next == NONE && self.f.rand() & 1 != 0 {
                        self.pick(0x1E);
                    } else {
                        self.pick(0x1F);
                    }
                }
                13 if attack(foe.action) => {}
                0 | 1 | 4 | 6 | 13 => {
                    let k = if self.f.rand() & 1 != 0 { 0x1E } else { 0x1F };
                    self.pick(k);
                }
                12 | 15 if self.chance(self.param(6)) && me.chr != 0xD && me.chr != 7 => self.f.action = 0x12,
                _ => {}
            }
        } else if self.chance(self.param(6)) {
            self.f.action = match me.chr {
                0xD => 0xE2,
                7 if me.b62 != 0xFF => 0xEC,
                7 => 0xED,
                _ => 0x12,
            };
        }
    }

    /// 0x20A920 (state 0, the foe off to the side): the turn: +0x62 sides 0xE9; walking (0x15..0x24) on; a run (5)
    /// stops; else a step (1 / 2: closer than 1.8) or, with +0x34, 0xB / 0xC.
    fn turn(&mut self) {
        let me = self.s();
        if me.b62 != 0xFF {
            self.f.action = 0xE9;
        } else if (0x15..0x25).contains(&me.action) {
        } else if me.action == 5 {
            self.f.action = NONE;
        } else if me.b34 == 0 {
            self.f.action = if f64::from(self.f.e45c) < 1.8 { 2 } else { 1 };
        } else {
            self.f.action = if f64::from(self.f.e45c) < 1.8 { 0xC } else { 0xB };
        }
    }

    /// 0x2040C8
    fn frame(&mut self) {
        self.f.action = NONE;
        self.f.ddcd = 0;
        self.f.dcf4 = 0;
        self.me().b41 = 0;
        if self.f.mode == 9 || self.f.e2e2 == 0xD || self.f.e2e2 == 0xF {
            // shortcut: tag battles' 0x20C190 (and 0x203F10 when it says so) are not ported; port with tag
            return;
        }
        let p84 = self.rec().w(0x84);
        let s = self.s();
        if s.state != s.gd30 {
            self.r().0[0x24] = s.gd30;
        }
        if s.state != 7 && s.state != 0 {
            self.r().0[0xF5] = 0;
        }
        self.habits();
        let s = self.s();
        if s.action != s.gd40 {
            if (2..4).contains(&s.state) {
                let r = self.r();
                (r.0[0x1C], r.0[0x1E], r.0[0x1F]) = (1, 0, 0);
            } else if s.state == 4 && s.gd30 == 0x10 {
                let w = self.ai4(p84 + 0x14);
                self.r().copy_weights(0x2A, w);
            }
        }
        let foe = self.foe();
        if (8..10).contains(&foe.state) && foe.g48 == 1 {
            self.r().0[0x1E] = 1;
            let w = self.ai4(p84 + 0x14);
            self.r().copy_weights(0x2A, w);
        }
        let s = self.s();
        if s.state != s.gd30 {
            let r = self.r();
            (r.0[0x14], r.0[0x19]) = (0, 0);
            self.my_state_changed();
            let s = self.s();
            if s.gd30 == 0x10 && s.state != 4 {
                self.r().0[6] = 0;
            }
        }
        self.foe_state_changed();
        if self.rec().0[6] == 1 {
            let s = self.s();
            if (s.state == 4 || s.state == 6) && self.f.dda4 as i16 >= 2 {
                self.r().0[6] = 0;
            } else {
                self.decide();
            }
        } else {
            self.by_state();
        }
        // the foe low on health: actions 0x86 / 0x89 are dropped unless the foe is in state 5 with +0x34 1, +0x39 not 2
        let foe = self.foe();
        if foe.health < 0x15 && (self.f.action == 0x86 || self.f.action == 0x89) && !(foe.state == 5 && foe.b34 == 1 && foe.b39 != 2) {
            self.f.action = NONE;
            self.r().0[6] = 0;
        }
        if self.f.action != NONE {
            let a = self.f.action;
            self.me().next = a;
        }
        self.guard_flag();
    }

    /// The switch 0x612410 on this side's state when no script runs: 0 0x204C0C; 4 / 6 the hold answers 0x206608 (0x22
    /// / 0x23, not right after state 0xA / 0xB); 7 the guard 0x202ED8; 8 the mash 0x208ED0 / 0x208FC8; 9..0xB the
    /// escapes 0x2067E0 (0x22 / 0x23) and 0x80 by chance, then 0x209688 / 0x209558; 0xC the wake-up 0x208CF0; 0xD
    /// 0x209838 in an attack; 0xE Kasumi's 0xAE -> 0x164 by chance; 0xF [64DCD0] the foe's action on entry.
    fn by_state(&mut self) {
        let (side, me) = (self.side, self.s());
        let before = self.rec().0[0x24];
        match me.state {
            0 => self.standing(),
            4 if before != 0xA => self.hold_answer(0x22),
            6 if before != 0xB => self.hold_answer(0x23),
            7 => self.guard(),
            8 => {
                self.mash_speed();
                self.mash();
            }
            9..=0xB => {
                if me.state == 0xA && before != 4 {
                    if me.action != 0x7F {
                        self.escape(0x22);
                    } else if me.g48 < 2 {
                        let p = u16::from(self.param(0xF));
                        let p = match me.gd30 {
                            5 | 0x10 => p >> 1,
                            2 | 3 => p - (p >> 2),
                            _ => p,
                        };
                        if self.chance(p) {
                            self.f.action = 0x80;
                        }
                    }
                } else if me.state == 0xB && before != 6 {
                    self.escape(0x23);
                }
                self.rise();
                self.rise_sway();
            }
            0xC => self.wake_up(),
            0xD if attack(me.action) => self.attack_on(),
            0xE => {
                if me.chr == 0 && me.action == 0xAE && me.g48 == 0xA && self.f.rand() & 1 != 0 {
                    self.f.action = 0x164;
                }
            }
            0xF if me.state != me.gd30 => self.f.sides[side].gcd0 = self.foe().action as u8,
            _ => {}
        }
    }

    /// 0x206608: in a hold (state 4 / 6) at its third frame ([64DC48] 3) the answer's delay rec +4 (by chance 10 / 100
    /// [64DD98], else [64DD98] + params [4] + a random number below params [5]; [64DDA4] 1 at chance params [0xD] the
    /// answer now, Lei Fang 4 waits too), then counted down while [64DC38] is 1; at 0 (or with the frames past
    /// [64DDA2]) list `k`'s answer to its own action 0x206798.
    fn hold_answer(&mut self, k: u32) {
        let (side, list) = (self.side, self.ai32(self.rec().w(0x78).wrapping_add(4 * k)));
        if list == 0 {
            return;
        }
        let me = self.s();
        if me.g48 == 3 {
            if self.f.dda4 as i16 == 1 && me.chr != 4 {
                self.r().0[2] = 0;
                if self.chance(self.param(0xD)) {
                    self.answer_to(list, me.action, 2, side);
                }
            } else {
                self.r().0[2] = 1;
                let t = if self.below(100) < 10 {
                    me.gd98 as u16
                } else {
                    let v = self.below(self.param(5).into());
                    v.wrapping_add(me.gd98 as u16).wrapping_add(self.param(4).into())
                };
                self.r().set_h(4, t);
            }
        }
        self.held_answer(list, me.action, 2, side);
    }

    /// 0x2067E0: thrown or held (states 0xA / 0xB, the foe's list `k`) the escape's delay rec +4 at the first frames
    /// ([64DC48] below 2: [64DD98], by chance 91 / 100 plus params [4] + a random number below params [5]; after
    /// state 0xA half of [4] and below twice [5]; 5 more outside story), then as 0x206608 the foe's list's escape
    /// from the foe's action 0x206988.
    fn escape(&mut self, k: u32) {
        let foe = self.side ^ 1;
        let list = self.ai32_of(foe, self.f.cpu[foe].w(0x78).wrapping_add(4 * k));
        if list == 0 {
            return;
        }
        let me = self.s();
        if me.g48 < 2 {
            self.r().0[2] = 1;
            let t = if self.below(100) >= 0x5B {
                me.gd98 as u16
            } else if me.gd30 == 0xA {
                let v = self.below(u16::from(self.param(5)) << 1);
                v.wrapping_add(me.gd98 as u16).wrapping_add((self.param(4) >> 1).into())
            } else {
                let v = self.below(self.param(5).into());
                v.wrapping_add(me.gd98 as u16).wrapping_add(self.param(4).into())
            };
            self.r().set_h(4, t);
            if self.f.e2e2 == 0 {
                let t = self.rec().h(4).wrapping_add(5);
                self.r().set_h(4, t);
            }
        }
        let a = self.foe().action;
        self.held_answer(list, a, 4, foe);
    }

    /// The count down of rec +4 while [64DC38] is 1 (rec +2 set): at 0, or before the frames reach [64DDA2], the
    /// answer to `a` in `list` (the bin of `of`).
    fn held_answer(&mut self, list: u32, a: u16, at: u32, of: usize) {
        if self.rec().0[2] != 1 {
            return;
        }
        if self.s().gc38 != 1 {
            self.r().0[2] = 0;
            return;
        }
        let t = self.rec().h(4).wrapping_sub(1);
        self.r().set_h(4, t);
        if t as i16 > 0 && i32::from(self.s().g48) < i32::from(self.f.dda2) {
            return;
        }
        self.answer_to(list, a, at, of);
        self.r().0[2] = 0;
    }

    /// 0x206798 / 0x206988: in `list` (6-byte records to 0xFFFF, the bin of `of`) the record for action `a`; its u16
    /// at `at` the action.
    fn answer_to(&mut self, list: u32, a: u16, at: u32, of: usize) {
        // shortcut: at most 256 records (the game reads on to a 0xFFFF; the lists end well before)
        for i in 0..256 {
            let q = list + 6 * i;
            let x = self.ai16_of(of, q);
            if x == NONE {
                return;
            }
            if x == a {
                self.f.action = self.ai16_of(of, q + at);
                return;
            }
        }
    }

    /// 0x202ED8 (state 7, guarding): +0x41 by the foe's attack's height +0x4E (2 standing, 3 crouching, 1 as my +0x34).
    fn guard(&mut self) {
        let k = self.foe().b4e;
        let b34 = self.s().b34;
        let g = match k {
            2 => 1,
            1 => {
                if b34 != 0 {
                    2
                } else {
                    1
                }
            }
            3 => 2,
            _ => return,
        };
        self.me().b41 = g;
    }

    /// 0x208ED0 (state 8): the mash speed [64DDD0] (1.0 on +0x5A 1) up by [64A9C0] to 2.0 at chance params [0x10],
    /// else down by [64A9C4] to 1.0; into +0x10.
    fn mash_speed(&mut self) {
        if self.s().b5a == 1 {
            self.me().gdd0 = 1.0;
        }
        let v = if self.chance(self.param(0x10)) { (self.s().gdd0 + 0.03).min(2.0) } else { (self.s().gdd0 - 0.01).max(1.0) };
        let m = self.me();
        (m.gdd0, m.f10) = (v, v);
    }

    /// 0x208FC8 (state 8): the throw escape's mash: not in story's first fights at EASY / NORMAL, and (but Tengu)
    /// only while it is below half its health and the foe not; at the first frame the chance rec +0xF0 (more by
    /// [64DBB0] + 1 each time; 0x209278(6)) to try, after 30 - [64DBB0] / 2 frames an action of [64DBA0] (0x6C, 0x6E,
    /// 0x6F, 0x70) by the weights +0xEC (Kasumi / Bass: list 0x27 for the third).
    fn mash(&mut self) {
        const ACTIONS: [u16; 4] = [0x6C, 0x6E, 0x6F, 0x70];
        let (me, foe) = (self.s(), self.foe());
        let off = |ai: &mut Self| {
            let r = ai.r();
            r.0[0xEB] = 0;
            r.set_h(0, 0);
        };
        let weak = me.chr == 0x11 || (foe.health >= foe.e4e8 >> 1 && me.health < me.e4e8 >> 1);
        if (self.f.e2e2 == 2 && self.f.e4cc < 2 && self.f.e520 < 2) || !weak {
            off(self);
        } else if me.g48 == 1 {
            if me.gd30 == 8 || self.rec().0[0xEB] != 0 {
                let n = self.f.dbb0.wrapping_add(self.rec().0[0xF0]).wrapping_add(1);
                self.r().0[0xF0] = n;
                self.mash_shift(6);
            }
            if self.rec().0[0xF0] as i8 >= 0x65 {
                self.r().0[0xF0] = 0x64;
            }
            let p = i32::from(self.rec().0[0xF0] as i8);
            if i32::from(self.below(100)) < p {
                let t = 0x1E - i32::from((self.f.dbb0 as i8) >> 1);
                let r = self.r();
                r.0[0xEB] = 1;
                r.set_h(0, t as u16);
            } else {
                off(self);
            }
        }
        if self.rec().0[0xEB] != 1 {
            return;
        }
        let t = self.rec().h(0).wrapping_sub(1);
        self.r().set_h(0, t);
        if t as i16 > 0 {
            return;
        }
        let foe = self.foe();
        if foe.b39 == 2 || foe.state == 1 {
            self.r().set_h(0, 1);
            return;
        }
        let r = self.below(100);
        let w = self.rec().0;
        let mut acc = u16::from(w[0xEC]) as i8 as u16;
        let mut i = 0;
        while r >= acc && i < 4 {
            i += 1;
            acc = acc.wrapping_add(w[0xEC + i] as i8 as u16);
        }
        // the game reads a fifth entry past its four (a stack word) when the weights sum below 100; none here
        self.f.action = ACTIONS.get(i).copied().unwrap_or(NONE);
        if i == 2 && (me.chr == 5 || me.chr == 0xD) {
            self.f.action = NONE;
            self.pick(0x27);
        }
    }

    /// 0x209278: the mash weights +0xEC..+0xEF shifted by `n` toward the one for the foe's throw +0x58 (0 / 1 the
    /// first, 2, 3, 4 / 5 the last): the others lose `n` / 3 each (what they lack below 0 off the gain).
    fn mash_shift(&mut self, n: i8) {
        let k = match self.foe().b58 {
            0 | 1 => 0,
            2 => 1,
            3 => 2,
            4 | 5 => 3,
            _ => return,
        };
        let (mut gain, cut) = (n, (n / 3) as u8);
        let r = self.r();
        for j in (0..4).filter(|&j| j != k) {
            let v = r.0[0xEC + j].wrapping_sub(cut);
            r.0[0xEC + j] = v;
            if (v as i8) < 0 {
                gain = gain.wrapping_add(v as i8);
                r.0[0xEC + j] = 0;
            }
        }
        r.0[0xEC + k] = r.0[0xEC + k].wrapping_add(gain as u8);
    }

    /// 0x209688 (states 9..0xB): the roll out: on the ground (+0x4B 1, [64DD70] not) by chance params [0x16] +
    /// params [0x17] / 16 x the frames down past 10 (to 16; at once from 6 when +0x28 is below 60 in or after state
    /// 9) +0x5B = 1, rec +0x16; then +0x5B 1 -> 2 after state 0xA / 0xB or against the foe's listed move (0x203408),
    /// else 2..4 by a random number below 5 (3 for 0 / 1), | 0x80.
    fn rise(&mut self) {
        let me = self.s();
        if me.b4b == 1 && me.gd70 != 1 {
            let n = if me.g48 == 1 { (me.g50.wrapping_add(1)) as i16 } else { me.g48 as i16 };
            let n = n.wrapping_sub(10).clamp(0, 0x10);
            let p = u16::from(self.param(0x16)).wrapping_add(u16::from(self.param(0x17) >> 4).wrapping_mul(n as u16)).min(0xFF);
            let now = me.b28 < 0x3C && (me.state == 9 || me.gd30 == 9) && n >= 6;
            if now || self.chance(p) {
                self.me().b5b = 1;
                self.r().0[0x16] = 1;
            }
        }
        let me = self.s();
        if me.b5b != 1 {
            return;
        }
        let k = if me.state == 0xA || me.gd30 == 0xA || me.state == 0xB || me.gd30 == 0xB || self.foe_move_listed() {
            2
        } else {
            let r = self.below(5) as u8;
            if r > 1 {
                r
            } else {
                3
            }
        };
        self.me().b5b = k | 0x80;
    }

    /// 0x203408: the foe's move +0x50 is in its character's list 0x3B52D8.
    fn foe_move_listed(&self) -> bool {
        let foe = self.foe();
        self.c.foe_moves.get(usize::from(foe.chr)).is_some_and(|l| l.contains(&foe.b50))
    }

    /// 0x209558 (states 9..0xB in the sways 0x23B / 0x23C): rec +0x17 at chance params [8]; at the fifth frame with
    /// nothing queued, by a chance 0x3B7F90 [level] (+ 50 against a foe in state 2 / 3, + 30 within 1.1) the sway
    /// up or down at random (0x2032A8).
    fn rise_sway(&mut self) {
        let me = self.s();
        if !(0x23B..0x23D).contains(&me.action) {
            return;
        }
        if self.chance(self.param(8)) {
            self.r().0[0x17] = 1;
        }
        let me = self.s();
        if me.next != NONE || me.g48 != 5 {
            return;
        }
        let mut add = if (2..4).contains(&self.foe().state) { 0x32 } else { 0 };
        if f64::from(self.f.e45c) < 1.1 {
            add += 0x1E;
        }
        let p = (exe32(self.c, 0x3B_7F90 + 4 * u32::from(self.f.e4d5)) as i32).wrapping_add(add);
        if i32::from(self.below(100)) < p {
            let up = self.f.rand() & 1 != 0;
            self.f.action = match (me.action == 0x23C, up) {
                (true, true) => 0xCD,
                (true, false) => 0xCC,
                (false, true) => 0xCB,
                (false, false) => 0xCA,
            };
        }
    }

    /// 0x208CF0 (state 0xC, down): the down timer 0x202BF8 on entry; while it runs ([64DCC8] 0) 0x208E58 counts it
    /// down (4 more at chance params [0x11]) and opens the wake-ups at 0 unless the foe's [64FC00] is 1 ([64DCC0]
    /// 20); then at chance params [0x12] a wake-up by a random direction (0x2032E8), else at the end of [64DCC0] the
    /// plain one.
    fn wake_up(&mut self) {
        let side = self.side;
        if self.s().state != self.s().gd30 {
            doa2::chooser::down_timer(self.f, self.d, side);
        }
        match self.s().gcc8 {
            0 => {
                let t = self.s().gcb8.wrapping_sub(1);
                self.me().gcb8 = t;
                if self.chance(self.param(0x11)) {
                    let t = self.s().gcb8.wrapping_sub(4);
                    self.me().gcb8 = t;
                }
                if self.s().gcb8 < 0 {
                    self.me().gcb8 = 0;
                }
                if self.s().gcb8 > 0 || self.foe().fc00 == 1 {
                    return;
                }
                let m = self.me();
                (m.gcc8, m.gcc0) = (1, 20);
            }
            1 => {
                if self.chance(self.param(0x12)) {
                    let dir = self.below(5);
                    self.f.action = doa2::chooser::wake_up(self.f, self.c, side, dir);
                }
                if self.f.action != NONE {
                    return;
                }
                let t = self.s().gcc0.wrapping_sub(1);
                self.me().gcc0 = t;
                if t < 0 {
                    self.f.action = doa2::chooser::wake_up(self.f, self.c, side, 0);
                }
            }
            _ => {}
        }
    }

    /// 0x209838 (state 0xD, attacking): once (rec +0x14) within 1.7 [64A9C8] at the hit's frame ([64DC40] 1,
    /// [64DD78] 0xC) by chance params [0x13] a side step 0xA4 / 0xA5 after a punch or kick not of group 2 (0x2033A0).
    fn attack_on(&mut self) {
        let me = self.s();
        if !(self.f.e45c < 1.7) || self.rec().0[0x14] != 0 || me.gc40 != 1 || me.gd78 != 0xC {
            return;
        }
        if self.chance(self.param(0x13)) {
            let g = match me.action {
                0x40..=0x47 => 0,
                0x48..=0x4F => 1,
                0x50..=0x57 => 2,
                0x58..=0x5F => 3,
                0x60..=0x67 => 4,
                _ => 0xFF,
            };
            if g != 2 && g != 0xFF {
                self.f.action = if self.f.rand() & 1 != 0 { 0xA5 } else { 0xA4 };
            }
        }
        self.r().0[0x14] = 1;
    }

    /// 0x204C0C (state 0): the think timer rec +0 (set while the fight opens, [64E4E1] 1; else on 0 a step: 0x205178
    /// or 0x205318, then 0x20A198 if none), the turn toward the foe 0x20A920, the timed moves (+0x19) and 0x20A9E0.
    fn standing(&mut self) {
        let side = self.side;
        let s = self.s();
        if self.f.e4e1 == 1 && self.f.dd4c != 1 {
            let level = u16::from(self.f.e4d5);
            if (2..4).contains(&self.f.e2e2) {
                let k = 3u16.wrapping_sub(self.f.e520.into()) & 0xFF;
                let v = self.below(15u16.wrapping_sub(level).wrapping_sub(k));
                let t = u16::from(self.param(0)).wrapping_add(v).wrapping_add(k);
                self.r().set_h(0, t);
            } else {
                let v = self.below(15u16.wrapping_sub(level));
                let t = u16::from(self.param(0)).wrapping_add(v);
                self.r().set_h(0, t);
            }
            if self.rec().h(0) != 0 {
                self.r().0[0x19] = 1;
            } else {
                self.r().0[0x19] = 0;
                self.retime();
            }
        } else if s.state != s.gd30 {
            self.settle();
        }
        if self.s().ga0 != 0 {
            if self.rec().h(0) as i16 > 0 {
                let t = self.rec().h(0).wrapping_sub(1);
                self.r().set_h(0, t);
            } else if self.s().chr == 0xD && self.rec().0[0x1C] == 1 && self.foe().state == 9 {
                self.follow_up();
            } else {
                self.facing_away();
            }
        } else {
            let way = self.s().b14.wrapping_sub(self.f.e460.into()).wrapping_add((side as u32) << 15).wrapping_add(0xAAA) & 0xFFFF;
            if way >= 0x1555 && !(f64::from(self.f.e45c) < 1.8) && self.rec().0[0xF1] == 0 {
                self.turn();
            } else if self.rec().0[0x17] == 1 {
                // shortcut: 0x20AD58 is not ported yet
            } else if self.rec().h(0) as i16 <= 0 {
                if self.rec().0[0x1C] == 1 {
                    self.follow_up();
                } else {
                    self.by_foe();
                }
                if self.f.action == NONE {
                    self.close_in();
                }
            } else if self.rec().0[0x19] == 1 {
                let t = self.rec().h(0).wrapping_sub(1);
                self.r().set_h(0, t);
                if t as i16 <= 0 {
                    self.r().0[0x19] = 0;
                    self.retime();
                }
            } else {
                self.close_in();
                let t = self.rec().h(0).wrapping_sub(1);
                self.r().set_h(0, t);
            }
        }
        if self.rec().0[6] == 0 {
            self.keep_clear();
        }
    }

    /// rec +0 = params [0] + a random number below params [1]
    fn retime(&mut self) {
        let v = self.below(self.param(1).into());
        let t = u16::from(self.param(0)).wrapping_add(v);
        self.r().set_h(0, t);
    }

    /// 0x20A198: the step toward the foe: the reach 2.0 against a foe in state 0xC (0xD attacking 0x202F50, 3 side stepping
    /// 0x202F60), else 1.3 [64A9CC]; Helena-like +0x62 sides 0x20A510; walking (0x15..0x24) on or the walk's side steps
    /// (+8 / +0x10) when no wall is 1.0 aside (0x203158); else the foe's queued action [64DD48] or 0x20A708.
    fn close_in(&mut self) {
        let (foe, d) = (self.foe(), self.f.e45c);
        let r = if foe.state == 0xC || (foe.state == 0xD && attack(foe.action)) || (foe.state == 3 && side_step(foe.action)) { 2.0 } else { 1.3 };
        let me = self.s();
        if me.b62 != 0xFF {
            return self.close_in_62(r);
        }
        if (0x15..0x25).contains(&me.action) {
            if self.farther(f64::from(2.8f32)) || me.g48 >= 0x79 {
                self.approach(r);
                if self.f.action == me.action {
                    self.f.action = NONE;
                }
            } else if d < r - 0.1 {
                match me.action {
                    0x19 => self.f.action = 0x18,
                    0x1A => self.f.action = 0x17,
                    _ => {}
                }
            }
            let me = self.s();
            let (turn, add) = match me.action {
                0x20 | 0x21 | 0x23 => (me.b3a != 0, 8),
                0x1F | 0x22 | 0x24 => (me.b3a == 0, 8),
                0x18 | 0x19 | 0x1B => (me.b3a != 0, 0x10),
                0x17 | 0x1A | 0x1C => (me.b3a == 0, 0x10),
                _ => return,
            };
            let way = if turn { me.b14.wrapping_add(0x4000) } else { me.b14.wrapping_sub(0x4000) };
            if self.wall_at(way, 1.0) {
                self.f.action = me.action.wrapping_add(add);
            }
            return;
        }
        let a = me.gd48;
        match a {
            1 | 5 => {
                if me.action == 5 {
                    if r - 0.1 < d {
                        self.f.action = 1;
                    }
                } else if 2.3 < d {
                    self.approach(r);
                } else if r - 0.1 < d {
                    self.f.action = 1;
                }
            }
            0xB => {
                if 2.3 < d {
                    self.approach(r);
                } else if r - 0.1 < d {
                    self.f.action = 0xB;
                }
            }
            _ => {
                if me.gd30 == 0 && a != NONE && me.g48 < 0xA {
                    self.f.action = a;
                } else {
                    self.approach(r);
                }
            }
        }
    }

    /// 0x20A510: 0x20A198 for sides with +0x62 set (a human-like stance; Lei Fang 4 her own walk 0xE8 / 0xEC)
    fn close_in_62(&mut self, r: f32) {
        let (me, d) = (self.s(), self.f.e45c);
        let t = d - r;
        if me.chr == 4 {
            if me.action == 0xEC {
                if 2.3 < d {
                    self.f.action = 0xE8;
                }
            } else if 2.0 < t {
                self.f.action = 0xE8;
            } else if r - 0.1 < d {
                self.f.action = 4;
            }
            return;
        }
        let a = me.gd48;
        if a == 0xE9 || a == 0xEE {
            if me.action == 0xEE {
                return;
            }
            if 2.3 < d {
                self.f.action = if 2.0 < t { 0xEB } else { 0xE9 };
            } else if r - 0.1 < d {
                self.f.action = 0xE9;
            }
            if self.f.action == 0xE9 && self.wall_at(me.b14, 1.0) {
                self.f.action = 0xF3 + ((self.f.rand() >> 1) & 1);
            }
        } else if me.gd30 == 0 && a != NONE && me.g48 < 0xA {
            self.f.action = a;
        } else if self.chance(self.param(6)) {
            if 2.0 < t {
                self.f.action = 0xEB;
            } else if r - 0.1 < self.f.e45c {
                self.f.action = 0xE9;
            }
        }
    }

    /// 0x20A708: by chance params [6] a run (5; Tengu 0x11 0xE8 / 0x1D) from 2.0 past the reach `r`, a dash (3) or
    /// the walk aside (0x21 / 0x22) from 0.4, a step (1) or walk (0x1F / 0x20) inside; level 5 up walks aside past 1.0.
    /// Stages 0x12 / 0x1A have no walk aside but for Tengu.
    fn approach(&mut self, r: f32) {
        let (me, d) = (self.s(), self.f.e45c);
        let t = d - r;
        let walks = me.chr == 0x11 || (self.f.e2e0 != 0x12 && self.f.e2e0 != 0x1A);
        if self.chance(self.param(6)) {
            if 2.0 < t {
                if me.chr != 0x11 {
                    self.f.action = 5;
                } else if me.state == 0 && (me.action == 0x1D || me.action == 0x15) {
                    self.f.action = NONE;
                } else {
                    self.f.action = if self.below(100) < 0x3D { 0xE8 } else { 0x1D };
                }
            } else if 0.4 < t {
                let a = self.f.rand();
                if a & 1 != 0 {
                    self.f.action = 3;
                } else if walks {
                    self.f.action = 0x21 + ((a >> 1) & 1);
                }
            } else if 0.0 < t {
                let a = self.f.rand();
                if a & 1 != 0 {
                    self.f.action = 1;
                } else if walks {
                    self.f.action = 0x1F + ((a >> 1) & 1);
                }
            }
        } else if self.f.e4d5 >= 5 && self.farther(1.0) && walks && !(0x15..0x25).contains(&me.action) {
            self.f.action = 0x1F + ((self.f.rand() >> 1) & 1);
        }
    }

    /// 0x20A9E0: the chosen move dropped (or turned into a side walk, 0x20C468) when a wall is behind it.
    fn keep_clear(&mut self) {
        let (me, a) = (self.s(), self.f.action);
        let level5 = self.f.e4d5 >= 5;
        // the walk aside 0x20C468 at the near / far limits `near` / `far` (`dist` to the wall)
        let wall_ahead = |ai: &mut Self, dist: f32, far: f64, near: f64, keep_far: bool| {
            if !ai.wall_at(me.b14, dist) && ai.farther(far) {
                return;
            }
            if ai.farther(near) || keep_far && level5 && ai.farther(1.0) && ai.f.rand() & 1 != 0 {
                ai.aside();
            } else {
                ai.f.action = NONE;
            }
        };
        let side_way = |turn: bool| if turn { me.b14.wrapping_add(0x4000) } else { me.b14.wrapping_sub(0x4000) };
        match a {
            1 | 5 => {
                if me.action == 5 {
                    wall_ahead(self, 1.8, 1.8, 1.8, true);
                } else {
                    wall_ahead(self, 1.0, 1.0, 1.0, true);
                }
            }
            0xB => {
                if !self.wall_at(me.b14, 1.0) && self.farther(1.0) {
                    return;
                }
                if self.farther(1.0) {
                    self.aside();
                } else {
                    self.f.action = 0xA;
                }
            }
            2 | 0xC => {
                if self.wall_at(me.b14.wrapping_add(0x8000), 1.0) {
                    self.f.action = if a == 2 { NONE } else { 0xA };
                }
            }
            3 | 0x10 => wall_ahead(self, 1.2, 1.2, 1.2, false),
            4 | 0x11 => {
                if self.wall_at(me.b14.wrapping_add(0x8000), 1.2) {
                    self.f.action = NONE;
                }
            }
            0x1F..=0x24 => {
                let turn = (me.b3a != 0) == matches!(a, 0x20 | 0x21 | 0x23);
                if self.wall_at(side_way(turn), 1.0) {
                    self.f.action = NONE;
                }
            }
            _ => {}
        }
    }

    /// 0x20C468: the walk aside (0x21 / 0x22) toward the side with the farther wall (0x306E88 at the ways +0x8000 and
    /// +0); not on stages 0x12 / 0x1A but for Tengu.
    fn aside(&mut self) {
        let me = self.s();
        if me.chr != 0x11 && (self.f.e2e0 == 0x12 || self.f.e2e0 == 0x1A) {
            return;
        }
        let back = self.g.first_hit(me.pos[0], me.pos[2], me.b14.wrapping_add(0x8000), 0).1;
        let ahead = self.g.first_hit(me.pos[0], me.pos[2], me.b14, 0).1;
        self.f.action = if (back <= ahead) == (me.b3a != 0) { 0x22 } else { 0x21 };
    }

    /// The switch 0x612380 on a change of this side's state.
    fn my_state_changed(&mut self) {
        let s = self.s();
        match s.state {
            0 => {
                self.r().0[0x16] = 0;
                self.me().next = NONE;
                let mut gone = false;
                if ((7..13).contains(&s.gd30) || s.gd30 == 15) && self.rec().0[0x18] == 1 && self.chance(self.param(8)) {
                    self.r().0[0x17] = 1;
                    gone = true;
                }
                if !gone && (2..4).contains(&s.gd30) && self.rec().0[0x1F] == 0 {
                    let d = match self.rec().0[0x1E] {
                        0 => self.param(0x1A) as i8,
                        2 => self.param(0x19) as i8,
                        _ => 0,
                    };
                    let i = usize::from(self.rec().0[0x1B] == 1);
                    self.r().add_weight(0x2A, i, d);
                    self.r().0[0x1F] = 1;
                }
                if self.s().action == 0xA {
                    self.me().gd48 = 0xA;
                }
                self.r().0[0x18] = 0;
            }
            2 | 3 | 5 | 0x10 => self.a4_a5(true),
            6 | 7 => {
                if (0xA4..0xA6).contains(&self.foe().gd40) {
                    self.r().0[0x25] = 0x7F;
                }
                if s.state == 7 {
                    if self.f.ef60 == 0 && self.f.db90 == 0 {
                        self.r().0[6] = 0;
                    }
                    self.r().0[0x16] = 0;
                    self.me().next = NONE;
                }
            }
            8 | 9 => self.hit_taken(),
            10 => {
                self.level_mark(2);
                self.r().add_weights(0x30, [-4, -4, 10, -2]);
                self.r().0[6] = 0;
                self.me().next = NONE;
                if self.rec().0[0xEB] == 1 && self.rec().0[0xF0] as i8 >= 0xB {
                    let r = self.r();
                    r.0[0xF0] = r.0[0xF0].wrapping_sub(10);
                }
            }
            11 => {
                if (0x6A..0x76).contains(&self.foe().gd40) {
                    self.r().0[0x1E] = 3;
                    let dl = self.param(0x18) as i8;
                    let i = usize::from(self.rec().0[0x1D] == 3);
                    self.r().add_weight(0x2A, i, dl);
                    self.r().0[0x1F] = 1;
                } else {
                    self.level_mark(3);
                    self.r().add_weights(0x30, [-4, -2, -4, 10]);
                }
                self.r().0[6] = 0;
                self.me().next = NONE;
            }
            12 | 15 => {
                let r = self.r();
                (r.0[6], r.0[0x16]) = (0, 0);
                self.me().next = NONE;
            }
            13 => self.a4_a5(false),
            _ => {}
        }
    }

    /// States 2 / 3 / 5 / 0x10 (a sidestep's 0xA4 / 0xA5: `clear` 0x18 after) and 0xD (a move 0x40..0x67): on +0x18 a
    /// chance by parameter 8 sets +0x17.
    fn a4_a5(&mut self, sidestep: bool) {
        let a = self.s().action;
        let hit = if sidestep { (0xA4..0xA6).contains(&a) } else { (0x40..0x68).contains(&a) };
        if hit && self.rec().0[0x18] == 1 && self.chance(self.param(8)) {
            self.r().0[0x17] = 1;
        }
        if sidestep {
            self.r().0[0x18] = 0;
        }
    }

    /// 0x20B1A8: the kind of the last hit taken (`k`) and its count +0x21 (+ parameter 0xA a repeat; else +0x23 = the
    /// count / (9 - level), parameter 9 the new count).
    fn level_mark(&mut self, k: u8) {
        let (pa, p9) = (self.param(0xA), self.param(9));
        let level = self.f.e4d5;
        let r = self.r();
        if r.0[0x20] == k {
            r.0[0x21] = (u16::from(r.0[0x21]) + u16::from(pa)).min(0xFF) as u8;
        } else {
            r.0[0x22] = r.0[0x20];
            let n = 9i32 - i32::from(level);
            r.0[0x23] = if n == 0 { 0 } else { (i32::from(r.0[0x21]) / n) as u8 };
            r.0[0x20] = k;
            r.0[0x21] = p9;
        }
    }

    /// States 8 / 9 (a hit taken) on their start.
    fn hit_taken(&mut self) {
        let foe = self.foe();
        if foe.b4e == 3 {
            self.level_mark(1);
            self.r().add_weights(0x30, [-2, 10, -4, -4]);
            match foe.b58 {
                5 => self.r().0[0x28] = (u16::from(self.rec().0[0x28]) + 0x40).min(0xFF) as u8,
                4 => self.r().0[0x28] = self.rec().0[0x28].saturating_sub(0x40),
                _ => {}
            }
        } else {
            self.level_mark(0);
            self.r().add_weights(0x30, [10, -2, -4, -4]);
            match foe.b58 {
                3 => self.r().0[0x27] = (u16::from(self.rec().0[0x27]) + 0x40).min(0xFF) as u8,
                2 => self.r().0[0x27] = self.rec().0[0x27].saturating_sub(0x40),
                _ => {}
            }
        }
        let foe = self.foe();
        if (0xA4..0xA6).contains(&foe.gd40) {
            let v = self.rec().0[0x25];
            self.r().0[0x25] = if foe.b4e == 3 { v.saturating_sub(0x20) } else { (u16::from(v) + 0x20).min(0xFF) as u8 };
        }
        let v = self.rec().0[0x26];
        self.r().0[0x26] = if self.foe().state == 2 { (u16::from(v) + 0x30).min(0xFF) as u8 } else { v.saturating_sub(0xC) };
        let s = self.s();
        if (2..4).contains(&s.gd30) || s.gd30 == 5 || s.gd30 == 0x10 {
            self.r().0[0x18] = 1;
        }
        let r = self.r();
        (r.0[6], r.0[0xF3], r.0[0xF2]) = (0, 0, 0);
        self.me().next = NONE;
        let s = self.s();
        let nine = s.gd30 == 8 && s.state == 9;
        if nine {
            let n = self.f.dbb0.wrapping_add(self.rec().0[0xF0]).wrapping_add(1);
            self.r().0[0xF0] = n;
        }
        if self.rec().0[0xEB] != 0 || nine {
            self.mash_shift(if nine { 9 } else { 6 });
            self.r().0[0xEB] = 0;
        }
    }

    /// The switch 0x6123D0 on a change of the foe's state (below 0xE).
    fn foe_state_changed(&mut self) {
        let foe = self.foe();
        if foe.state == foe.gd30 {
            return;
        }
        let p84 = self.rec().w(0x84);
        match foe.state {
            0 => self.r().0[0x15] = 0,
            7 => self.r().0[0x1E] = 2,
            8..=0xB => {
                let w = self.ai4(p84 + 0x18);
                self.r().copy_weights(0x30, w);
            }
            0xC => {
                let r = self.r();
                (r.0[0x1C], r.0[6]) = (0, 0);
            }
            0xD => {
                if (0x40..0x68).contains(&foe.action) {
                    self.r().0[6] = 0;
                }
            }
            5 => {
                // 0x204A30: in story's first fights at EASY / NORMAL always; else when either side has 61 health up by
                // chance (1 - level / 8) x 100 x (1 - the foe's health ratio) (soft doubles)
                let me = self.s();
                let go = if (me.gdd8 != 0 && me.state == 0) || (me.health < 0x3D && foe.health < 0x3D) {
                    true
                } else {
                    let r = f64::from(self.below(100) as i32 as f32);
                    let t = (1.0 - f64::from(f32::from(self.f.e4d5) * 0.125)) * 100.0;
                    r < t * (1.0 - f64::from(f32::from(foe.health) / f32::from(foe.e4e8)))
                };
                if go && me.state == 0 {
                    self.throw_answer();
                }
            }
            _ => {}
        }
    }

    /// 0x20C770: against the foe's throw (0x6A..0x71) within 2.0 the answer script: 0x106 / 0x109, 0x107 / 0x108
    /// (0x10A with the foe's [48F9A2] 0).
    fn throw_answer(&mut self) {
        if !(self.f.e45c < 2.0) {
            return;
        }
        // shortcut: in tag battles the partner (0x203B68) is the one asked; port with tag
        let foe = self.foe();
        let id = match foe.action {
            0x6A | 0x6C | 0x6D => 0x106,
            0x6B | 0x70 | 0x71 => 0x109,
            0x6E if foe.f9a2 == 0 => 0x10A,
            0x6E => 0x107,
            0x6F if foe.f9a2 == 0 => 0x10A,
            0x6F => 0x108,
            _ => return,
        };
        self.script(id);
    }

    /// 0x20BA20: the foe's habits, its actions as they start into the ring +0xA8 (while +0xE9: set by the foe's
    /// [64DC48] 1, its first frame).
    fn habits(&mut self) {
        let foe = self.foe();
        if foe.g48 == 1 {
            self.r().0[0xE9] = 1;
        }
        if self.rec().0[0xE9] != 1 {
            return;
        }
        match foe.state {
            0 => {
                if foe.g48 != 0xA {
                    return;
                }
                let e8 = usize::from(self.rec().0[0xE8]);
                if self.rec().h(0xA8 + 4 * (e8.wrapping_sub(1) & 0xF)) == 0 || self.s().state == 0xA {
                    self.r().0[0xE9] = 0;
                    return;
                }
                self.push(0, foe.b34);
            }
            1 => {
                if foe.g48 == 0xA && (0xA0..0xA4).contains(&foe.action) {
                    self.push(foe.action - 0xA, foe.b34);
                }
            }
            2 | 3 => {
                if (1..3).contains(&foe.b39) && (foe.next != NONE || foe.b4b == 0) {
                    if foe.gd30 == 0xA {
                        self.repeat();
                    }
                    let foe = self.foe();
                    self.push(foe.action, foe.b34);
                }
            }
            5 | 0x10 => {
                if foe.b39 != foe.gd38 && foe.b39 == 1 {
                    self.push(foe.action, foe.b34);
                }
            }
            8..=0xB => {
                if foe.state != foe.gd30 {
                    self.push(NONE, foe.b34);
                }
            }
            0xD => {
                if foe.g48 == 0xA && !(0x40..0x68).contains(&foe.action) {
                    self.push(foe.action, foe.b34);
                }
            }
            4 | 6 | 7 | 0xC | 0xE | 0xF => self.r().0[0xE9] = 0,
            _ => {}
        }
    }

    /// 0x20B960: an entry into the foe ring.
    fn push(&mut self, a: u16, b34: u8) {
        let r = self.r();
        let i = usize::from(r.0[0xE8] & 0xF);
        r.set_h(0xA8 + 4 * i, a);
        r.0[0xAA + 4 * i] = b34;
        r.0[0xE8] = (r.0[0xE8].wrapping_add(1)) & 0xF;
        (r.0[0xE9], r.0[0xEA]) = (0, 0);
    }

    /// 0x20B9B0: the ring's last entry again.
    fn repeat(&mut self) {
        let r = self.r();
        let i = usize::from(r.0[0xE8] & 0xF);
        let j = (i.wrapping_sub(1)) & 0xF;
        let (a, b) = (r.h(0xA8 + 4 * j), r.0[0xAA + 4 * j]);
        r.set_h(0xA8 + 4 * i, a);
        r.0[0xAA + 4 * i] = b;
        r.0[0xE8] = (r.0[0xE8].wrapping_add(1)) & 0xF;
        (r.0[0xE9], r.0[0xEA]) = (0, 0);
    }

    /// 0x20C530: the guard this frame (+0x41: 1 standing, 2 crouching) from the action and the next, as the human's
    /// 0x20FBA8.
    fn guard_flag(&mut self) {
        let s = self.s();
        if s.ga0 != 0 || s.state != 0 {
            return;
        }
        let a = s.action;
        let mut g = None;
        if a == 2 || a == 0xC6 || (a == 0xC8 && s.g48 >= 8) || (s.chr == 7 && a == 0xF0 && s.g48 >= 6) {
            g = Some(1);
        } else if a == 0xC || a == 0xC7 || (a == 0xC9 && s.g48 >= 8) || (s.chr == 7 && a == 0xF1 && s.g48 != 0) {
            g = Some(2);
        }
        if s.next == 2 || s.next == 0xC6 {
            g = Some(1);
        } else if s.next == 0xC || s.next == 0xC7 {
            g = Some(2);
        }
        if let Some(g) = g {
            self.me().b41 = g;
        }
        if !(0x15..0x25).contains(&a) {
            return;
        }
        let g = if a == 0x1E || a == 0x16 {
            1
        } else if i32::from(s.b3a) != i32::from(self.f.e45a ^ self.side as u8 ^ s.x2e78) {
            match a {
                0x1F | 0x17 | 0x24 | 0x1C => 2,
                0x23 | 0x1B => 1,
                _ => return,
            }
        } else {
            match a {
                0x20 | 0x18 | 0x23 | 0x1B => 2,
                0x24 | 0x1C => 1,
                _ => return,
            }
        };
        self.me().b41 = g;
    }
}

/// Byte `a` of the executable's data the CPU reads (Common::cpu's blocks; 0 outside them).
/// 0x202F50: actions 0x40..0x68 (the attacks)
fn attack(a: u16) -> bool {
    (0x40..0x68).contains(&a)
}
/// 0x202F60: actions 0xA4 / 0xA5 (the side steps)
fn side_step(a: u16) -> bool {
    (0xA4..0xA6).contains(&a)
}

fn exe16(c: &Common, a: u32) -> u16 {
    u16::from_le_bytes([exe(c, a), exe(c, a + 1)])
}

fn exe32(c: &Common, a: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| exe(c, a + i as u32)))
}

fn exe(c: &Common, a: u32) -> u8 {
    c.cpu.iter().find_map(|(at, b)| a.checked_sub(*at).and_then(|i| b.get(i as usize)).copied()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::Cpu;

    #[test]
    fn weights_clamp_as_the_game() {
        let mut r = Cpu::default();
        r.copy_weights(0x30, [1, 250, 0, 10]);
        assert_eq!(r.h(0x34), 261);
        r.add_weight(0x30, 1, 10);
        assert_eq!((r.0[0x31], r.h(0x34)), (255, 266));
        r.add_weight(0x30, 0, -5);
        assert_eq!((r.0[0x30], r.h(0x34)), (0, 265));
        r.add_weights(0x30, [-4, 10, 0, -20]);
        assert_eq!((&r.0[0x30..0x34], r.h(0x34)), (&[1u8, 255, 1, 1][..], 258));
    }
}
