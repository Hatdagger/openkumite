//! The PS2 game's code at 0x12b000..0x131000, ported (engine addition): see `prog` for the conventions.
//!
//! The battle manager block at 0x1f5288 (`BM`): +0x00 a word passed by the flow, +0x0a the flow state (h),
//! +0x0c the game mode (h), +0x10 / +0x18 counters, +0x2e.. the match settings (+0x32 rounds .., +0x36 the
//! round timer setting, +0x38 the player count (h, 0x1f52c0), +0x3a the rounds to win (h, 0x1f52c2), +0x3c the
//! time setting (h, 0x1f52c4), +0x40 (h, 0x1f52c8)), +0x10c the players' records (0x58 bytes each, 0x1f5394),
//! +0x270 / +0x274 the two fighters (0x1f54f8 / 0x1f54fc), +0x28c, +0x290 / +0x294 flags.
//!
//! State: none (the game's memory)

use super::super::Machine;

/// The battle manager block.
const BM: u32 = 0x1f5288;
/// Its flow state (h).
const BM_STATE: u32 = 0x1f5292;
/// The game mode (h).
const BM_MODE: u32 = 0x1f5294;
/// The player count (h).
const BM_PLAYERS: u32 = 0x1f52c0;
/// The rounds to win (h).
const BM_ROUNDS: u32 = 0x1f52c2;
/// The players' records (0x58 bytes each).
const RECORDS: u32 = 0x1f5394;
/// The two fighters' pointers.
const FIGHTER0: u32 = 0x1f54f8;
const FIGHTER1: u32 = 0x1f54fc;
/// gp - 0x6900: the demo / attract kind (0 in a real match).
const DEMO: u32 = 0x20d5f0;
/// The global settings block at 0x1f4070 (+0x1b8 / +0x1bc the screen fade request words, +0x1d8 a float,
/// +0x1f8 / +0x1fc).
const G: u32 = 0x1f4070;

#[allow(unused_variables, clippy::too_many_arguments)]
impl Machine {
    fn players(&self) -> i32 {
        self.ram.ri16(BM_PLAYERS) as i32
    }

    fn mode(&self) -> i16 {
        self.ram.ri16(BM_MODE)
    }

    /// (lh v + 15 if negative) >> 4 == 3: the fighter's +0x12 state group is 3.
    fn group3(&self, f: u32) -> bool {
        let v = self.ram.ri16(f + 0x12) as i32;
        let v = if v > -1 { v } else { v + 0xf };
        (v >> 4) == 3
    }

    /// 0x12b9e4: the battle flow started (state 1) unless it is already running (state 1, or 2..7 ignored only
    /// when above 7): from state 0 or 2..7 it posts screen request 1 and records `a0`.
    pub(crate) fn f_12b9e4(&mut self, a0: u32) {
        let st = self.ram.ri16(BM_STATE);
        if st == 1 {
            return;
        }
        if st < 2 {
            if st != 0 {
                return;
            }
        } else if st >= 8 {
            return;
        }
        self.f_12fcb4(1);
        self.ram.w32(BM, a0);
        self.ram.w16(BM_STATE, 1);
        self.ram.w32(BM + 0x18, 0);
    }

    /// 0x12ba5c: the battle flow ends (state 2): by game mode 2 (request 0, record `a0`), mode 5 (goes to state 7
    /// with request 6 instead), or from state 7 (the records closed with kind 2).
    pub(crate) fn f_12ba5c(&mut self, a0: u32) {
        let st = self.ram.ri16(BM_STATE);
        if (st as u16) >= 8 {
            return;
        }
        match st {
            0 | 1 | 3 | 4 | 5 | 6 => {
                let mode = self.mode();
                if (mode as u16) >= 10 {
                    return;
                }
                match mode {
                    2 => {
                        self.f_12fcb4(0);
                        self.ram.w32(BM, a0);
                    }
                    5 => {
                        self.ram.w32(BM, 1);
                        self.ram.w16(BM_STATE, 7);
                        self.ram.w32(BM + 0x18, 0);
                        self.ram.w32(BM + 0x28c, 2);
                        self.f_12fcb4(6);
                        return;
                    }
                    _ => return,
                }
            }
            7 => {
                self.f_12bc8c(2);
                self.ram.w32(BM, 1);
            }
            _ => return,
        }
        self.ram.w16(BM_STATE, 2);
        self.ram.w32(BM + 0x18, 0);
    }

    /// 0x12bc8c: every active player record (bit 0) closed by 0x12f4b8 with kind `a0`.
    pub(crate) fn f_12bc8c(&mut self, a0: u32) {
        let mut i = 0i32;
        while i < self.players() {
            let r = RECORDS.wrapping_add((i as u32).wrapping_mul(0x58));
            if self.ram.r16(r) & 1 != 0 {
                self.f_12f4b8(r, a0);
            }
            i += 1;
        }
    }

    /// 0x12bd8c: whether the flow runs and the flow's input word (*BM+0x48) has bit 0x40.
    pub(crate) fn f_12bd8c(&mut self, a0: u32) -> u32 {
        if self.ram.ri16(BM_STATE) == 0 {
            return 0;
        }
        let p = self.ram.r32(BM + 0x48);
        (self.ram.r32(p) & 0x40 != 0) as u32
    }

    /// 0x12be24: the count of player records in state 2 (and state 3 too when `a0`), stored at BM+0x10.
    pub(crate) fn f_12be24(&mut self, a0: u32) -> u32 {
        let n = self.players();
        let mut c = 0u32;
        for i in 0..n {
            let s = self.ram.ri16(RECORDS + (i as u32) * 0x58 + 6);
            if s == 2 {
                c = c.wrapping_add(1);
            }
            if a0 != 0 && s == 3 {
                c = c.wrapping_add(1);
            }
        }
        self.ram.w16(0x1f5298, c as u16);
        c
    }

    /// 0x12bf58: in game mode 2, records in state 3 with a negative +0x18 get 0x30c; when no record is in
    /// state 2 any more the flow is started (0x12b9e4).
    pub(crate) fn f_12bf58(&mut self) {
        self.bf58_v0();
    }

    /// 0x12bf58's body, giving the v0 it leaves (0x130b50 passes it on to op 25): 0 for an unknown mode, the
    /// jump target 0x12c008 for modes other than 2, the state-2 count, or 0x12b9e4's leftover (1; 0 when the
    /// flow state is 8 or more).
    fn bf58_v0(&mut self) -> u32 {
        let mode = self.mode();
        if (mode as u16) >= 10 {
            return 0;
        }
        if mode != 2 {
            return 0x12c008;
        }
        let mut i = 0i32;
        while i < self.players() {
            let r = RECORDS + (i as u32) * 0x58;
            if self.ram.ri16(r + 6) == 3 && self.ram.ri32(r + 0x18) < 0 {
                self.ram.w32(r + 0x18, 0x30c);
            }
            i += 1;
        }
        let c = self.f_12be24(0);
        if c != 0 {
            return c;
        }
        let v = (self.ram.ri16(BM_STATE) < 8) as u32;
        self.f_12b9e4(0);
        v
    }

    /// 0x12c064: the count of player records in state 1 or 2.
    pub(crate) fn f_12c064(&mut self) -> u32 {
        let n = self.players();
        let mut c = 0u32;
        for i in 0..n {
            let s = self.ram.ri16(RECORDS + (i as u32) * 0x58 + 6);
            if s == 1 {
                c = c.wrapping_add(1);
            }
            if s == 2 {
                c = c.wrapping_add(1);
            }
        }
        c
    }

    /// 0x12c1c8: the record `a0` gets flag 4 (the winner mark): kind 0 only if no record has it yet, kind 1
    /// clears it from all records first; other kinds do nothing.
    pub(crate) fn f_12c1c8(&mut self, a0: u32, a1: u32) {
        if a1 == 0 {
            let n = self.players();
            let mut c = 0;
            for i in 0..n {
                if self.ram.r16(BM + 0x10c + (i as u32) * 0x58) & 4 != 0 {
                    c += 1;
                }
            }
            if c != 0 {
                return;
            }
        } else if a1 == 1 {
            let mut i = 0i32;
            while i < self.players() {
                let r = BM + 0x10c + (i as u32) * 0x58;
                let v = self.ram.r16(r) & 0xfffb;
                self.ram.w16(r, v);
                i += 1;
            }
        } else {
            return;
        }
        let v = self.ram.r16(a0) | 4;
        self.ram.w16(a0, v);
    }

    /// 0x12cdcc: the match statistics counted for the record `a0` closing with kind `a1` (not in a demo, only in
    /// game mode 2 or an unknown mode, not for kind 0): kind 2 also adds a win (+0x6c0, the levels +0x6c8, the
    /// time +0x6c4 at 0x1f5578, and the character bit at 0x1f4bd0); then the round counts by the record's +0x10
    /// (1, below 6, else) and the save flag 0x1f5598.
    pub(crate) fn f_12cdcc(&mut self, a0: u32, a1: u32) {
        if self.ram.r32(DEMO) != 0 {
            return;
        }
        let mode = self.mode() as u16;
        if mode < 10 && mode != 2 {
            return;
        }
        let k = a1 as i32;
        if k == 0 {
            return;
        }
        let s = 0x1f5578;
        if k == 2 {
            let v = self.ram.r32(s + 0x6c0).wrapping_add(1);
            self.ram.w32(s + 0x6c0, v);
            let v = (self.ram.ri16(a0 + 0x10) as i32 as u32).wrapping_add(self.ram.r32(s + 0x6c8));
            self.ram.w32(s + 0x6c8, v);
            let v = self.ram.r32(s + 0x6c4).wrapping_add(self.ram.r32(a0 + 0x14));
            self.ram.w32(s + 0x6c4, v);
            self.ram.w32(s + 0x20, 1);
            let sh = (self.ram.ri16(a0 + 0xa) as u32) & 0x1f;
            let v = (1u32 << sh) | self.ram.r32(0x1f4bd0);
            self.ram.w32(0x1f4bd0, v);
        }
        let lv = self.ram.ri16(a0 + 0x10);
        let at = if lv == 1 {
            s + 0x6b4
        } else if lv < 6 {
            s + 0x6b8
        } else {
            s + 0x6bc
        };
        let v = self.ram.r32(at).wrapping_add(1);
        self.ram.w32(at, v);
        self.ram.w32(0x1f5598, 1);
    }

    /// 0x12cef8: a won round counted in the character's statistics (0x2c bytes each at 0x1f5970 by the
    /// record's +0xa): versus (`a1` 0: +8, +0xa, the per-opponent +0xe table) or not (+4, +6), the total +2, the
    /// best streak +0xc from the record's +0x38; the save flag. Not in a demo or game modes 0 1 4 9.
    pub(crate) fn f_12cef8(&mut self, a0: u32, a1: u32) {
        let t = (self.ram.ri16(a0 + 0xa) as i32 as u32).wrapping_mul(0x2c).wrapping_add(0x1f5970);
        if self.ram.r32(DEMO) != 0 {
            return;
        }
        let mode = self.mode() as u16;
        if mode < 10 && matches!(mode, 0 | 1 | 4 | 9) {
            return;
        }
        let inc = |m: &mut Machine, a: u32| {
            let v = m.ram.r16(a).wrapping_add(1);
            m.ram.w16(a, v);
        };
        if a1 == 0 {
            inc(self, t + 8);
            inc(self, t + 0xa);
            let o = self.ram.r32(self.ram.r32(a0 + 0x28) + 0x24);
            let k = self.ram.ri16(o + 0xe) as i32 as u32;
            inc(self, (t + 0xe).wrapping_add(k << 1));
        } else {
            inc(self, t + 4);
            inc(self, t + 6);
        }
        inc(self, t + 2);
        if (self.ram.r16(t + 0xc) as i32) < self.ram.ri32(a0 + 0x38) {
            let v = self.ram.r16(a0 + 0x38);
            self.ram.w16(t + 0xc, v);
        }
        self.ram.w32(0x1f5598, 1);
    }

    /// 0x12cfe0: a lost round counted in the character's statistics (+0xa versus, +6 otherwise); the save flag.
    /// Not in a demo or game modes 0 1 4 9.
    pub(crate) fn f_12cfe0(&mut self, a0: u32, a1: u32) {
        let t = (self.ram.ri16(a0 + 0xa) as i32 as u32).wrapping_mul(0x2c).wrapping_add(0x1f5970);
        if self.ram.r32(DEMO) != 0 {
            return;
        }
        let mode = self.mode() as u16;
        if mode < 10 && matches!(mode, 0 | 1 | 4 | 9) {
            return;
        }
        let at = if a1 != 0 { t + 6 } else { t + 0xa };
        let v = self.ram.r16(at).wrapping_add(1);
        self.ram.w16(at, v);
        self.ram.w32(0x1f5598, 1);
    }

    /// 0x12e00c: the rank the record `a0` reaches in the ranking table of kind `a1` (0 by +0x50 unsigned, 1 by
    /// +0x38, 2 by +0x40; 0x1c-byte entries from 0x20df30 for 0x20df2c entries), or -1 (also in a demo, or for
    /// kinds 0 and 1 when the match settings are below the ranking minimums).
    pub(crate) fn f_12e00c(&mut self, a0: u32, a1: u32) -> u32 {
        if self.ram.r32(DEMO) != 0 {
            return u32::MAX;
        }
        let k = a1 as i32;
        if (0..2).contains(&k) && (self.ram.ri16(0x1f4bb4) < 3 || self.ram.ri16(0x1f4be2) < 2 || self.ram.ri16(0x1f4be4) < 2) {
            return u32::MAX;
        }
        let (table, field, off) = match k {
            0 => (0x1f5628u32, 0x50u32, 0xcu32),
            1 => (0x1f5740, 0x38, 0x10),
            2 => (0x1f5858, 0x40, 0x14),
            _ => return u32::MAX,
        };
        let first = self.ram.ri32(0x20df30);
        let end = self.ram.ri32(0x20df2c).wrapping_add(first);
        if first >= end {
            return u32::MAX;
        }
        let v = self.ram.r32(a0 + field);
        let mut i = first;
        while i < end {
            let e = self.ram.r32((i as u32).wrapping_mul(0x1c).wrapping_add(table) + off);
            let below = if k == 0 { e < v } else { (v as i32) < (e as i32) };
            if !below {
                return i as u32;
            }
            i += 1;
        }
        u32::MAX
    }

    /// 0x12e1c0: the record `a1` entered into the ranking table of kind `a3` at rank `a0` (the entries below
    /// moved down one): the 4-byte name `a2`, the character, +0x24, the game mode and the three scores.
    pub(crate) fn f_12e1c0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        // An unknown kind leaves the base register (t6) as the caller had it; the callers pass 0..2.
        let base: u32 = match a3 as i32 {
            0 => 0x1f5628,
            1 => 0x1f5740,
            2 => 0x1f5858,
            _ => 0,
        };
        let rank = a0 as i32;
        let e = a0.wrapping_mul(0x1c).wrapping_add(base);
        let first = self.ram.ri32(0x20df30);
        let end = self.ram.ri32(0x20df2c).wrapping_add(first);
        if rank >= end || rank < first {
            return;
        }
        let mut i = end - 2;
        while i >= rank {
            let s = (i as u32).wrapping_mul(0x1c).wrapping_add(base);
            self.ram.copy(s + 0x1c, s, 0x1c);
            i -= 1;
        }
        for k in 0..4 {
            let b = self.ram.r8(a2 + k);
            self.ram.w8(e + k, b);
        }
        let v = self.ram.r16(a1 + 0xa);
        self.ram.w16(e + 0x18, v);
        let v = self.ram.r32(a1 + 0x24);
        self.ram.w32(e + 8, v);
        let v = self.ram.r16(BM_MODE);
        self.ram.w16(e + 0x1a, v);
        let v = self.ram.r32(a1 + 0x50);
        self.ram.w32(e + 0xc, v);
        let v = self.ram.r32(a1 + 0x38);
        self.ram.w32(e + 0x10, v);
        let v = self.ram.r32(a1 + 0x40);
        self.ram.w32(e + 0x14, v);
    }

    /// 0x12e8a8: empty in the game (called for a fighter's record when a round ends).
    pub(crate) fn f_12e8a8(&mut self, a0: u32) {}

    /// 0x12f39c: a player record (`a0`) leaves the match (`a1` 0 for good, 1 closed): in game mode 2 it is
    /// entered into the kind 1 ranking (name at 0x1f4bb0, or the default at 0x20c6c8) and set to state 3 or
    /// closed; in mode 5 it goes to state 2 and the flow ends. Records in state 0 or 3 are left alone.
    pub(crate) fn f_12f39c(&mut self, a0: u32, a1: u32) {
        let s = self.ram.ri16(a0 + 6);
        if s == 0 || s == 3 {
            return;
        }
        let mode = self.mode();
        if (mode as u16) >= 10 {
            return;
        }
        match mode {
            2 => {
                let r = self.f_12e00c(a0, 1);
                if self.ram.r8(0x1f4bb0) == 0 {
                    if (r as i32) >= 0 {
                        self.f_12e1c0(r, a0, 0x20c6c8, 1);
                    }
                } else if (r as i32) >= 0 {
                    self.f_12e1c0(r, a0, 0x1f4bb0, 1);
                }
                if a1 == 0 {
                    self.ram.w16(a0 + 6, 3);
                    self.ram.w32(a0 + 0x18, u32::MAX);
                } else if a1 == 1 {
                    self.f_12f4b8(a0, 1);
                }
            }
            5 => {
                self.ram.w16(a0 + 6, 2);
                self.ram.w32(a0 + 0x18, 0);
                self.f_12ba5c(1);
            }
            _ => {}
        }
    }

    /// 0x12f4b8: a player record (`a0`) closed (kind `a1`; non-zero counts the statistics, marks it 0x10 and
    /// ends the flow when nobody plays any more); only bit 0 of its flags kept.
    pub(crate) fn f_12f4b8(&mut self, a0: u32, a1: u32) {
        if self.ram.ri16(a0 + 6) == 0 {
            return;
        }
        if a1 != 0 {
            self.f_12cdcc(a0, a1);
        }
        let v = self.ram.r16(a0) & 1;
        self.ram.w16(a0, v);
        self.ram.w16(a0 + 6, 0);
        self.ram.w32(a0 + 0x18, 0);
        if a1 != 0 {
            self.ram.w16(a0, v | 0x10);
            if self.f_12c064() == 0 {
                self.f_12ba5c(1);
            }
        }
    }

    /// 0x12f9b0: the round record `a0` reset for a new round (`a1` non-zero keeps the first-round flag
    /// 0x400000): which side's player record plays (0x20 / 0x40 and the 0x10000.. pairing bits), the last
    /// round (0x100000), before the first (0x200000), the round time from the time setting (or the mode's),
    /// +0x1c the round timer setting and +0x20.
    pub(crate) fn f_12f9b0(&mut self, a0: u32, a1: u32) {
        if self.mode() == 2 {
            let r = self.ram.r32(a0 + 0x18);
            self.f_12a8ac(0, r);
        }
        let demo = self.ram.r32(DEMO);
        if demo != 0 && demo == 3 {
            self.ram.w16(0x1f52be, 0xff);
        }
        let first = self.ram.r32(a0) & 0x400000;
        self.ram.w32(a0, 0);
        if a1 == 0 || first != 0 {
            let v = self.ram.r32(a0) | 0x400000;
            self.ram.w32(a0, v);
        }
        let p0 = self.ram.ri16(BM + 0x112) == 2;
        let p1 = self.ram.ri16(BM + 0x16a) == 2;
        let or = |m: &mut Machine, b: u32| {
            let v = m.ram.r32(a0) | b;
            m.ram.w32(a0, v);
        };
        if p0 {
            or(self, 0x20);
        }
        if p1 {
            or(self, 0x40);
        }
        if p0 && !p1 {
            or(self, 0x10000);
        }
        if !p0 && p1 {
            or(self, 0x20000);
        }
        if p0 && p1 {
            or(self, 0x40000);
        }
        if !p0 && !p1 {
            or(self, 0x80000);
        }
        let r = self.ram.ri32(a0 + 0x18).wrapping_add(1);
        let last = (self.ram.ri16(BM_ROUNDS) as i32).wrapping_mul(2).wrapping_sub(1);
        if r >= last {
            or(self, 0x100000);
        }
        if self.ram.ri32(a0 + 0x18) < 0 {
            or(self, 0x200000);
        }
        if p0 {
            self.f_12e8a8(RECORDS);
        }
        if p1 {
            self.f_12e8a8(0x1f53ec);
        }
        // SLES-50203 0x12fb1c..0x12fb70 loads 1000/2000/3000/4500/50 and 3000 for mode 5.
        let hz = self.frame_rate();
        let t = match self.ram.r16(0x1f52c4) {
            0 => Some(20 * hz),
            1 => Some(40 * hz),
            2 => Some(60 * hz),
            3 => Some(90 * hz),
            4 | 6 => Some(u32::MAX),
            5 => Some(hz),
            _ => None,
        };
        if let Some(t) = t {
            self.ram.w32(a0 + 0x10, t);
        }
        if self.ram.r32(DEMO) == 7 {
            self.ram.w32(a0 + 0x10, u32::MAX);
        } else if self.mode() == 5 {
            self.ram.w32(a0 + 0x10, 60 * hz);
        }
        if self.mode() != 4 {
            let v = self.ram.ri16(0x1f52be) as i32 as u32;
            self.ram.w32(a0 + 0x1c, v);
        }
        let v = self.ram.ri16(0x1f52c8) as i32 as u32;
        self.ram.w32(a0 + 0x20, v);
    }

    /// 0x12fc28: the round record `a0` reset for a match (+0x14 from 0x1f52ba) and for its first round
    /// (0x12f9b0 with `a1`, which the game passes through in a1).
    pub(crate) fn f_12fc28(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 4, 0);
        self.ram.w32(a0 + 8, 0);
        self.ram.w32(a0 + 0xc, 0);
        let v = self.ram.ri16(0x1f52ba) as i32 as u32;
        self.ram.w32(a0 + 0x14, v);
        self.ram.w32(a0 + 0x18, 0);
        self.ram.w32(a0 + 0x24, 0);
        self.f_12f9b0(a0, a1);
        self.ram.w32(a0 + 0x2c, 0);
        self.ram.w32(a0 + 0x30, 0);
    }

    /// 0x12fcb4: a screen request `a0` posted (0x1f4228, then 0x124d2c with 0x4000).
    pub(crate) fn f_12fcb4(&mut self, a0: u32) {
        self.ram.w32(0x1f4228, a0);
        self.f_124d2c(0x4000);
    }

    /// 0x12fcd8: the round timer (`a0` + 0x10) counted down while not 0, never below -1.
    pub(crate) fn f_12fcd8(&mut self, a0: u32) {
        let t = self.ram.r32(a0 + 0x10);
        if t == 0 {
            return;
        }
        let v = t.wrapping_sub(1);
        self.ram.w32(a0 + 0x10, v);
        if (v as i32) < -1 {
            self.ram.w32(a0 + 0x10, u32::MAX);
        }
    }

    /// 0x12fd00: the round record's phase (+8) stepped: 3 and 4 the fight (0x130404), 5 the round intro
    /// (0x12fee8), 6 the time-over check (0x130404 with 1). Gives the fight's result (5 when the round is
    /// decided), else -1 (op 25 stores it as the script's result).
    pub(crate) fn f_12fd00(&mut self, a0: u32) -> u32 {
        match self.ram.r32(a0 + 8) {
            3 | 4 => self.f_130404(a0, 0),
            5 => {
                self.f_12fee8(a0);
                u32::MAX
            }
            6 => {
                self.f_130404(a0, 1);
                u32::MAX
            }
            _ => u32::MAX,
        }
    }

    /// 0x12fd80: the overlay flags (0x140b10) set from the fighter `a1`'s state: 0 first; then, if the round
    /// record `a0` is not finished (0x1800) and 0x140b74 allows, the fighter's +0x12c / +0x134 / +0x13c bits pick
    /// 1, 0x101, 0x201, 0x301 by its +0x12 low nibble group; -1 last.
    pub(crate) fn f_12fd80(&mut self, a0: u32, a1: u32) {
        self.f_140b10(0);
        'done: {
            if self.ram.r32(a0) & 0x1800 != 0 {
                break 'done;
            }
            if self.f_140b74() != 0 {
                break 'done;
            }
            if self.ram.r32(a1 + 0x12c) & 8 == 0 {
                break 'done;
            }
            let o = self.ram.r32(a1 + 0x24);
            if self.ram.r32(o + 0x128) & 0x400_0000 != 0 {
                self.f_140b10(1);
            }
            if self.ram.r32(a1 + 0x12c) & 0x40 != 0 && self.ram.r32(a1 + 0x13c) & 0x200_0000 == 0 && self.ram.ri16(a1 + 0x7d6) < 0 {
                if self.ram.r16(a1 + 0x12) & 0xf0 != 0 {
                    self.f_140b10(0x101);
                } else {
                    self.f_140b10(1);
                }
            }
            if self.ram.r32(a1 + 0x134) & 0x2000 == 0 {
                break 'done;
            }
            if self.ram.r16(a1 + 0x12) & 0xf0 != 0 {
                self.f_140b10(0x201);
            } else {
                self.f_140b10(1);
            }
            if self.ram.r32(a1 + 0x12c) & 0x40 == 0 {
                break 'done;
            }
            if self.ram.r32(a1 + 0x13c) & 0x200_0000 != 0 {
                break 'done;
            }
            if self.ram.ri16(a1 + 0x7d6) >= 0 {
                break 'done;
            }
            if self.ram.r16(a1 + 0x12) & 0xf0 != 0 {
                self.f_140b10(0x301);
            } else {
                self.f_140b10(1);
            }
        }
        self.f_140b10(u32::MAX);
    }

    /// The round timer counted down (0x12fcd8) unless a fighter is out (flags 0x18) or in state group 3.
    fn tick_timer_unless_down(&mut self, a0: u32, f0: u32, f1: u32) {
        if self.ram.r32(f0) & 0x18 != 0 || self.ram.r32(f1) & 0x18 != 0 {
            return;
        }
        if self.group3(f0) || self.group3(f1) {
            return;
        }
        self.f_12fcd8(a0);
    }

    /// 0x12fee8: the round intro steps (the overlay task from 0x140b2c, its step at +0x14 low byte and counter
    /// +0x18): 1 starts it, 2 waits 10 frames, 3 the "round" call (fade requests, sound 0x128, 46 frames or a
    /// skip), 4 the "fight" call (sound 0x129), 5 the finish wait; then the screen restored and the step reset.
    pub(crate) fn f_12fee8(&mut self, a0: u32) {
        let f0 = self.ram.r32(BM + 0x270);
        let f1 = self.ram.r32(BM + 0x274);
        let t = self.f_140b2c();
        let step = self.ram.r8(t + 0x14);
        let next_step = |m: &mut Machine| {
            m.ram.w32(G + 0x1f8, 0);
            m.ram.w32(t + 0x18, 0);
            let v = m.ram.r32(t + 0x14).wrapping_add(1);
            m.ram.w32(t + 0x14, v);
            m.f_147678();
        };
        let finish = |m: &mut Machine| {
            m.ram.w32(G + 0x1b8, 0x1a);
            m.f_124d2c(0x1000);
            m.ram.w32(G + 0x1f8, 0);
            // The game passes 0x1f4300 to both (their signatures take none).
            m.f_140abc();
            m.f_140880();
            m.ram.w32(t + 0x14, 0);
            m.f_11cf54(0);
        };
        match step {
            1 => {
                self.ram.w32(G + 0x1f8, 4);
                self.ram.w32(G + 0x1fc, 0xa);
                let v = self.ram.r32(t + 0xc);
                self.ram.w32(t + 0x1c, v);
                self.ram.w32(t + 0x18, 0);
                self.f_140880();
                let v = self.ram.r32(t + 0x14).wrapping_add(1);
                self.ram.w32(t + 0x14, v);
            }
            2 => {
                let v = self.ram.r32(t + 0x18).wrapping_add(1);
                self.ram.w32(t + 0x18, v);
                if (v as i32) >= 10 {
                    next_step(self);
                }
            }
            3 => {
                self.ram.w32(G + 0x1b8, 0x10);
                self.f_124d2c(0x1000);
                self.tick_timer_unless_down(a0, f0, f1);
                if self.ram.r32(t + 0x18) == 0 {
                    self.ram.w32(a0 + 0x34, 0x12);
                    self.ram.w32(a0 + 0x38, u32::MAX);
                    self.f_124d2c(0x100);
                    self.ram.w32(G + 0x1b8, 0);
                    self.ram.w32(G + 0x1bc, 3);
                    self.f_124d2c(0x400);
                    self.ram.w32(G + 0x1b8, 0xa);
                    self.ram.w32(G + 0x1bc, 0x800);
                    self.f_124d2c(0x400);
                    self.ram.w32(G + 0x1b8, 4);
                    self.ram.w32(G + 0x1bc, 0x600);
                    self.f_124d2c(0x400);
                    let v = if self.ram.r32(a0) & 0x200 != 0 { 0x8490 } else { 0x8290 };
                    self.ram.w32(G + 0x1bc, v);
                    self.ram.w32(G + 0x1b8, 3);
                    self.f_124d2c(0x400);
                    self.ram.w32(G + 0x1b8, 8);
                    self.ram.wf32(G + 0x1d8, 1.0);
                    self.f_124d2c(0x400);
                    self.ram.w32(a0 + 0x34, 0x13);
                    self.ram.w32(a0 + 0x38, u32::MAX);
                    self.f_124d2c(0x100);
                    // The game passes (1, 0).
                    self.f_14089c(1);
                }
                if self.ram.r32(t + 0x18) == 1 {
                    self.ram.w32(G + 0x1f8, 0);
                }
                if self.ram.r32(t + 0x1c) == self.ram.r32(t + 0xc) {
                    self.ram.w32(G + 0x1f8, 4);
                    self.ram.w32(G + 0x1fc, 0xa);
                    // The game passes (0x300, 0x128, 0x7f00, 0).
                    self.f_1c5128(0x300, 0x128);
                }
                let v = self.ram.r32(t + 0x18).wrapping_add(1);
                self.ram.w32(t + 0x18, v);
                if self.f_140af4(u32::MAX) == 4 || self.ram.ri32(t + 0x18) >= 0x2e {
                    next_step(self);
                }
            }
            4 => {
                self.tick_timer_unless_down(a0, f0, f1);
                if self.ram.r32(t + 0x18) == 0 {
                    self.ram.w32(G + 0x1b8, 0xa);
                    self.ram.w32(G + 0x1bc, 0x800);
                    self.f_124d2c(0x400);
                    self.ram.w32(G + 0x1b8, 4);
                    self.ram.w32(G + 0x1bc, 0x600);
                    self.f_124d2c(0x400);
                    let v = if self.ram.r32(a0) & 0x200 != 0 { 0x8290 } else { 0x8490 };
                    self.ram.w32(G + 0x1bc, v);
                    self.ram.w32(G + 0x1b8, 3);
                    self.f_124d2c(0x400);
                    self.ram.w32(G + 0x1b8, 8);
                    let f = self.ram.rf32(0x20bf98);
                    self.ram.wf32(G + 0x1d8, f);
                    self.f_124d2c(0x400);
                    self.ram.w32(a0 + 0x34, 0x13);
                    self.ram.w32(a0 + 0x38, u32::MAX);
                    self.f_124d2c(0x100);
                    // The game passes (1, 0).
                    self.f_1409b4(1);
                }
                let v = self.ram.r32(t + 0x18).wrapping_add(1);
                self.ram.w32(t + 0x18, v);
                if (v as i32) >= 0x2e {
                    finish(self);
                    return;
                }
                if self.ram.r32(t + 0x1c) != self.ram.r32(t + 0xc) {
                    return;
                }
                let s = ((self.ram.r32(t + 0x14) as i32) >> 8) as u32;
                self.ram.w32(G + 0x1f8, s);
                if s == 0 {
                    self.ram.w32(G + 0x1f8, 4);
                    self.ram.w32(G + 0x1fc, 0xf);
                }
                self.ram.w32(t + 0x18, 0);
                let v = self.ram.r32(t + 0x14).wrapping_add(1);
                self.ram.w32(t + 0x14, v);
                // The game passes (0x300, 0x129, 0x7f00, 0).
                self.f_1c5128(0x300, 0x129);
                self.f_11cf54(0x1e);
            }
            5 => {
                if self.ram.ri32(t + 0x18) < 5 {
                    self.f_11cf54(4);
                } else {
                    self.f_11cf54(2);
                }
                let v = self.ram.r32(t + 0x18).wrapping_add(1);
                self.ram.w32(t + 0x18, v);
                if self.f_140af4(u32::MAX) == 4 || self.ram.ri32(t + 0x18) >= 0x2e {
                    finish(self);
                }
            }
            _ => {}
        }
    }

    /// 0x130404: the fight phase of the round record `a0`: the timer counted down (unless a fighter is in state
    /// group 3). `a1` non-zero (time over): the 0x1f4268 overlay from the pad, both fighters stopped (flag 8)
    /// when time is out or one is down (0x10); gives 0 or the last fighter's flags. `a1` 0: the side counters
    /// (+0x50 / +0x54 of each record), the hit-pause bits cleared (and 0x140af4(6)), time over decided by the
    /// remaining health ratio (0x800 with 0x200 / 0x400 / 0x80 draw), a knock-out (0x10) decided (0x100 double,
    /// 0x200, 0x400); gives 5 when the round is decided, else -1.
    pub(crate) fn f_130404(&mut self, a0: u32, a1: u32) -> u32 {
        let mut res = u32::MAX;
        let s0 = self.ram.r32(BM + 0x270);
        let s2 = self.ram.r32(BM + 0x274);
        let s3 = self.ram.r32(s0 + 0x18);
        let s4 = self.ram.r32(s2 + 0x18);
        if !self.group3(s0) && !self.group3(s2) {
            self.f_12fcd8(a0);
        }
        let or = |m: &mut Machine, a: u32, b: u32| {
            let v = m.ram.r32(a) | b;
            m.ram.w32(a, v);
        };
        let stop_if_active = |m: &mut Machine, f: u32| {
            let v = m.ram.r32(f);
            if v & 1 != 0 {
                m.ram.w32(f, v | 8);
            }
        };
        if a1 != 0 {
            let v = ((self.ram.r16(0x1f4d3a) & 0xe8) == 0xe0) as u32;
            self.ram.w32(0x1f4268, v);
            if self.ram.r32(a0 + 0x10) == 0 {
                let v = self.ram.r32(s0);
                if v & 1 != 0 {
                    self.ram.w32(s0, v | 8);
                    or(self, s2, 8);
                }
            }
            if self.ram.r32(s2) & 0x10 != 0 {
                stop_if_active(self, s0);
            }
            if self.ram.r32(s0) & 0x10 == 0 {
                return 0;
            }
            let v = self.ram.r32(s2);
            if v & 1 == 0 {
                return 0;
            }
            let v = v | 8;
            self.ram.w32(s2, v);
            return v;
        }
        let p = self.ram.r32(a0);
        let inc = |m: &mut Machine, a: u32| {
            let v = m.ram.r32(a).wrapping_add(1);
            m.ram.w32(a, v);
        };
        if p & 0x20 != 0 && p & 0x40 == 0 {
            inc(self, s3 + 0x54);
            inc(self, s3 + 0x50);
        }
        let p = self.ram.r32(a0);
        if p & 0x40 != 0 && p & 0x20 == 0 {
            inc(self, s4 + 0x54);
            inc(self, s4 + 0x50);
        }
        if self.ram.r32(s0 + 0x134) & 1 != 0 || self.ram.r32(s2 + 0x134) & 1 != 0 {
            let v = self.ram.r32(s0 + 0x134) & 0xffff_fffe;
            self.ram.w32(s0 + 0x134, v);
            let v = self.ram.r32(s2 + 0x134) & 0xffff_fffe;
            self.ram.w32(s2 + 0x134, v);
            self.f_140af4(6);
        }
        if self.ram.r32(a0 + 0x10) == 0 {
            stop_if_active(self, s0);
            stop_if_active(self, s2);
            let ratio = |m: &Machine, f: u32| {
                let max = m.ram.ri32(f + 0x254);
                let cur = m.ram.ri32(f + 0x244);
                max.wrapping_sub(cur) as f32 / max as f32
            };
            let f2 = ratio(self, s0);
            let f1 = ratio(self, s2);
            let v1 = self.ram.r32(a0);
            self.ram.w32(a0, v1 | 0x800);
            let v = if f2 == f1 {
                v1 | 0x880
            } else if f1 < f2 {
                self.ram.r32(a0) | 0x200
            } else {
                self.ram.r32(a0) | 0x400
            };
            self.ram.w32(a0, v);
            res = 5;
        }
        let v;
        if self.ram.r32(s0) & 0x10 != 0 {
            if self.ram.r32(s2) & 0x10 != 0 {
                v = (self.ram.r32(a0) & 0xffff_f7ff) | 0x100;
            } else {
                stop_if_active(self, s2);
                v = (self.ram.r32(a0) & 0xffff_f7ff) | 0x400;
            }
        } else if self.ram.r32(s2) & 0x10 != 0 {
            stop_if_active(self, s0);
            v = (self.ram.r32(a0) & 0xffff_f7ff) | 0x200;
        } else {
            return res;
        }
        self.ram.w32(a0, v);
        5
    }

    /// 0x130788: a round won counted on the fighters' +0x14 (h): both before the first round; otherwise by the
    /// result: a draw (0x80000) by chance, a double (0x40000) by who was still standing (+0x38 of the records,
    /// then the first record's flag 4), else the side of 0x20000.
    pub(crate) fn f_130788(&mut self, a0: u32) {
        let s0 = self.ram.r32(BM + 0x270);
        let s1 = self.ram.r32(BM + 0x274);
        let r0 = self.ram.r32(s0 + 0x18);
        let r1 = self.ram.r32(s1 + 0x18);
        let inc = |m: &mut Machine, f: u32| {
            let v = m.ram.r16(f + 0x14).wrapping_add(1);
            m.ram.w16(f + 0x14, v);
        };
        if self.ram.ri32(a0 + 0x18) >= 0 {
            inc(self, s0);
            inc(self, s1);
            return;
        }
        let p = self.ram.r32(a0);
        let second = if p & 0x80000 != 0 {
            self.f_1ebc38() & 0x10000 == 0
        } else if p & 0x40000 != 0 {
            if self.ram.r32(r0 + 0x38) != 0 {
                true
            } else if self.ram.r32(r1 + 0x38) != 0 {
                false
            } else {
                self.ram.r16(r0) & 4 != 0
            }
        } else {
            p & 0x20000 != 0
        };
        inc(self, if second { s1 } else { s0 });
    }

    /// 0x13086c: the end-of-round camera / effect call (0x12a95c) when a side won (0x30000): 10 when a player
    /// beat the computer (0x10200 / 0x20400 both set), else -10; 15 for a perfect (0x2000) unless a ring-out
    /// (0x800) or time over (0x1000).
    pub(crate) fn f_13086c(&mut self, a0: u32) {
        let p = self.ram.r32(a0);
        if p & 0x30000 == 0 {
            return;
        }
        let won = (p & 0x10200) == 0x10200 || (p & 0x20400) == 0x20400;
        let v: i32 = if p & 0x800 != 0 || p & 0x1000 != 0 {
            if won {
                10
            } else {
                -10
            }
        } else if p & 0x2000 != 0 {
            if won {
                15
            } else {
                -10
            }
        } else if won {
            10
        } else {
            -10
        };
        self.f_12a95c(v as u32, 0);
    }

    /// One side's round win (0x130944): the winner's +0x14 counted, perfect (0x2000) when the loser had no
    /// damage left, 0x1000 when the winner was hit flag 0x20; in game mode 5 the loser record's +0x2e from the
    /// time left.
    fn round_win_side(&mut self, a0: u32, winner: u32, loser: u32, loser_rec: u32, side_bit: u32) {
        let v = self.ram.r16(winner + 0x14).wrapping_add(1);
        self.ram.w16(winner + 0x14, v);
        if self.ram.r32(loser + 0x244) == 0 {
            let v = self.ram.r32(a0) | 0x2000;
            self.ram.w32(a0, v);
        }
        if self.ram.r32(winner) & 0x20 != 0 {
            let v = self.ram.r32(a0) | 0x1000;
            self.ram.w32(a0, v);
        }
        if self.ram.r32(a0) & side_bit == 0 || self.mode() != 5 {
            return;
        }
        let t0 = self.ram.r16(loser + 0x244);
        self.ram.w16(loser_rec + 0x2e, t0);
        if self.ram.r32(DEMO) == 7 {
            return;
        }
        let mut a2 = self.ram.ri32(a0 + 0x10);
        if a2 <= -1 {
            a2 = 0;
        }
        let v1 = t0 as i16 as i32;
        let max = self.ram.ri32(loser + 0x254);
        if v1 >= max || v1 < 0 {
            let v = self.ram.r16(loser + 0x254).wrapping_sub(1);
            self.ram.w16(loser_rec + 0x2e, v);
        }
        let max = self.ram.ri32(loser + 0x254);
        let d = a2.wrapping_mul(max) / 0x1c20;
        let v = (self.ram.r16(loser_rec + 0x2e) as u32).wrapping_sub(d as u32) as u16;
        self.ram.w16(loser_rec + 0x2e, v);
        if (v as i16) < 0 {
            self.ram.w16(loser_rec + 0x2e, 0);
        }
    }

    /// 0x130944: the round's winner counted (0x200 the first fighter's side won: the second's +0x14 counted as
    /// the game does, 0x400 the other), then the end-of-round call (0x13086c).
    pub(crate) fn f_130944(&mut self, a0: u32) {
        let a3 = self.ram.r32(BM + 0x270);
        let t1 = self.ram.r32(BM + 0x274);
        let t2 = self.ram.r32(a3 + 0x18);
        let t3 = self.ram.r32(t1 + 0x18);
        if self.ram.r32(a0) & 0x200 != 0 {
            self.round_win_side(a0, t1, a3, t2, 0x20);
        }
        if self.ram.r32(a0) & 0x400 != 0 {
            self.round_win_side(a0, a3, t1, t3, 0x40);
        }
        self.f_13086c(a0);
    }

    /// 0x130b50: the round's pending damage taken back from the playing sides' records (+0x50 minus +0x54,
    /// +0x54 cleared), then the records' state check (0x12bf58), whose leftover v0 is the result (op 25 stores
    /// it).
    pub(crate) fn f_130b50(&mut self, a0: u32) -> u32 {
        let f0 = self.ram.r32(BM + 0x270);
        let f1 = self.ram.r32(BM + 0x274);
        let undo = |m: &mut Machine, r: u32| {
            let v = m.ram.r32(r + 0x50).wrapping_sub(m.ram.r32(r + 0x54));
            m.ram.w32(r + 0x50, v);
            m.ram.w32(r + 0x54, 0);
        };
        if self.ram.r32(a0) & 0x20 != 0 {
            let r = self.ram.r32(f0 + 0x18);
            undo(self, r);
        }
        if self.ram.r32(a0) & 0x40 != 0 {
            let r = self.ram.r32(f1 + 0x18);
            undo(self, r);
        }
        self.bf58_v0()
    }

    /// 0x130bd0: the next round started: the round number (+0x18) counted if not negative, +0x24 = 2 (3 when
    /// it stays negative), the phase (+8) 1.
    pub(crate) fn f_130bd0(&mut self, a0: u32) {
        let r = self.ram.ri32(a0 + 0x18);
        let v = if r < 0 {
            3
        } else {
            let n = r.wrapping_add(1);
            self.ram.wi32(a0 + 0x18, n);
            if n >= 0 {
                2
            } else {
                3
            }
        };
        self.ram.w32(a0 + 0x24, v);
        self.ram.w32(a0 + 8, 1);
    }

    /// 0x130c00: a match won by the player record `a1` (fighter `a2`, opponent `a3`, `a4` 1 versus the
    /// computer): the pending damage settled, versus: the win streak (+0x38, best +0x34); else the wins +0x40
    /// (perfect +0x48 when the fighter lost no round), in game mode 2 the unlock bits for beating opponents 0xd
    /// and 0xe; the statistics (0x12cef8), the winner mark (0x12c1c8), and 0x12a59c unless a double (0x40000).
    pub(crate) fn f_130c00(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        if self.f_12bd8c(0) != 0 {
            let v = self.ram.r32(a1 + 0x50).wrapping_sub(self.ram.r32(a1 + 0x54));
            self.ram.w32(a1 + 0x50, v);
        }
        self.ram.w32(a1 + 0x54, 0);
        if a4 == 0 {
            let v = self.ram.ri32(a1 + 0x38).wrapping_add(1);
            self.ram.wi32(a1 + 0x38, v);
            if self.ram.ri32(a1 + 0x34) < v {
                self.ram.wi32(a1 + 0x34, v);
            }
        } else {
            if self.ram.ri16(a2 + 0x14) == 0 {
                let v = self.ram.r32(a1 + 0x48).wrapping_add(1);
                self.ram.w32(a1 + 0x48, v);
            }
            let v = self.ram.r32(a1 + 0x40).wrapping_add(1);
            self.ram.w32(a1 + 0x40, v);
            if self.mode() == 2 {
                if self.ram.ri16(a3 + 0xe) == 0xd {
                    let v = self.ram.r32(0x1f4bd4) | 1;
                    self.ram.w32(0x1f4bd4, v);
                    self.ram.w32(BM + 0x290, 1);
                }
                if self.ram.r32(BM + 0x290) != 0 && self.ram.ri16(a3 + 0xe) == 0xe {
                    let v = self.ram.r32(0x1f4bd4) | 2;
                    self.ram.w32(0x1f4bd4, v);
                    self.ram.w32(BM + 0x294, 1);
                }
            }
        }
        self.f_12cef8(a1, a4);
        self.f_12c1c8(a1, 1);
        if self.ram.r32(a0) & 0x40000 == 0 {
            self.f_12a59c(0);
        }
    }

    /// 0x130d70: a match lost by the player record `a1` (`a3` 1 versus the computer): the pending damage
    /// settled, versus: the streak reset (in game mode 2 the record leaves, 0x12f39c with 1); in mode 2 against
    /// the computer the record leaves (0x12f39c with 0) or, when the flow's input allows a continue, 0x12a59c;
    /// the statistics (0x12cfe0).
    pub(crate) fn f_130d70(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if self.f_12bd8c(0) != 0 {
            let v = self.ram.r32(a1 + 0x50).wrapping_sub(self.ram.r32(a1 + 0x54));
            self.ram.w32(a1 + 0x50, v);
        }
        self.ram.w32(a1 + 0x54, 0);
        if a3 == 0 {
            if self.mode() == 2 {
                self.f_12f39c(a1, 1);
            }
            self.ram.w32(a1 + 0x38, 0);
        } else if self.mode() == 2 {
            if self.f_12bd8c(a1) != 0 {
                self.f_12a59c(0);
            } else {
                self.f_12f39c(a1, 0);
            }
        }
        self.f_12cfe0(a1, a3);
    }

    /// 0x130e30: the match decided after a round by the fighters' round wins (+0x14) against the rounds to win:
    /// the first fighter's side won (0x4000) or the second's (0x8000), with the playing records' match win /
    /// loss (0x130c00 / 0x130d70), phase 9, gives 1; nobody yet (or a tie, round record +0x18 = -1): phase 8,
    /// gives 0 (op 25 stores it as the script's result).
    pub(crate) fn f_130e30(&mut self, a0: u32) -> u32 {
        let s2 = self.ram.r32(BM + 0x270);
        let s1 = self.ram.r32(BM + 0x274);
        let s5 = self.ram.r32(s2 + 0x18);
        let s4 = self.ram.r32(s1 + 0x18);
        let s3 = (self.ram.r32(a0) & 0x40000 == 0) as u32;
        let w0 = self.ram.ri16(s2 + 0x14);
        let n = self.ram.ri16(BM_ROUNDS);
        // 0: undecided, 1: the second fighter's side won (0x4000), 2: the first's (0x8000).
        let outcome;
        if w0 < n {
            if self.ram.ri16(s1 + 0x14) < self.ram.ri16(BM_ROUNDS) {
                outcome = if self.ram.ri16(s2 + 0x14) < self.ram.ri16(BM_ROUNDS) { 0 } else { 2 };
            } else {
                outcome = 1;
            }
        } else {
            let w1 = self.ram.ri16(s1 + 0x14);
            if w1 < n {
                outcome = if self.ram.ri16(s2 + 0x14) < self.ram.ri16(BM_ROUNDS) { 0 } else { 2 };
            } else if w0 < w1 {
                outcome = 1;
            } else if w1 < w0 {
                outcome = 2;
            } else {
                self.ram.w32(a0 + 0x18, u32::MAX);
                outcome = 0;
            }
        }
        match outcome {
            1 => {
                let v = self.ram.r32(a0) | 0x4000;
                self.ram.w32(a0, v);
                if v & 0x20 != 0 {
                    self.f_130c00(a0, s5, s2, s1, s3);
                }
                if self.ram.r32(a0) & 0x40 != 0 {
                    self.f_130d70(a0, s4, s1, s3);
                }
                self.ram.w32(a0 + 8, 9);
                1
            }
            2 => {
                let v = self.ram.r32(a0) | 0x8000;
                self.ram.w32(a0, v);
                if v & 0x40 != 0 {
                    self.f_130c00(a0, s4, s1, s2, s3);
                }
                if self.ram.r32(a0) & 0x20 != 0 {
                    self.f_130d70(a0, s5, s2, s3);
                }
                self.ram.w32(a0 + 8, 9);
                1
            }
            _ => {
                self.ram.w32(a0 + 8, 8);
                0
            }
        }
    }

    /// 0x130fc0: a player gave up / the match was abandoned by side `a1` (0 the first record: the second
    /// side's record leaves unless game mode 2, 1 the other way): gives 1 when a record left in a one-sided
    /// match (0x30000), else 0; nothing in mode 2 while the flow's input allows a continue.
    pub(crate) fn f_130fc0(&mut self, a0: u32, a1: u32) -> u32 {
        let mut res = 0u32;
        let f0 = self.ram.r32(BM + 0x270);
        let f1 = self.ram.r32(BM + 0x274);
        let s4 = self.ram.r32(f0 + 0x18);
        let s3 = self.ram.r32(f1 + 0x18);
        if self.mode() == 2 && self.f_12bd8c(0) != 0 {
            return 0;
        }
        self.f_12bf58();
        if self.ram.r32(a0) & 0x40000 == 0 {
            let leave = match a1 {
                0 => (self.ram.r32(a0) & 0x40 != 0).then_some(s3),
                1 => (self.ram.r32(a0) & 0x20 != 0).then_some(s4),
                _ => None,
            };
            if let Some(r) = leave {
                if self.mode() != 2 {
                    self.f_12f39c(r, 0);
                }
                res = 1;
            }
        }
        if self.ram.r32(a0) & 0x30000 == 0 {
            res = 0;
        }
        res
    }
}
