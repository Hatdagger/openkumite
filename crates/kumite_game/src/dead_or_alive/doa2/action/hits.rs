//! The hits (SLUS_200.71 0x2CAEC0, the fight frame's after the copies 0x2BFA08): who may be thrown (0x2CEDD0), the
//! throws that reach (0x2CF490 / 0x2CEFF0) and land (0x2CF568), then the hits the hit task 0x278790 found (+0x3E).
//! Read op by op from the executable (doa2core RE.md "Session 13").

use super::Ac;
use crate::dead_or_alive::doa2;
use crate::dead_or_alive::doa2::commands::NONE;
use crate::dead_or_alive::doa2::ground::Ground;
use crate::dead_or_alive::doa2::vmath::{atan2, cos16, sin16};

impl Ac<'_> {
    /// 0x2B52A0 (the fight frame's first): per player [64FB90] / [64FB98] cleared in neutral or with [64FB78] 1,
    /// [64FB00] out of state 9; the place 0x531B80 + 0x20p (x, bone 2's y, z) kept with the one before.
    pub(in crate::dead_or_alive::doa2) fn places(&mut self) {
        for s in &mut self.f.sides {
            if s.state == 0 || s.fb78 == 1 {
                (s.fb90, s.fb98) = (0, 0);
            }
            if s.state != 9 {
                s.fb00 = 0;
            }
            s.place = [[s.pos[0], s.sk.joints[2][1], s.pos[2]], s.place[0]];
        }
    }

    /// 0x2CAEC0: the frame's throws and hits.
    pub(in crate::dead_or_alive::doa2) fn hits(&mut self, g: &Ground) {
        self.f.fca2 = 0;
        for s in &mut self.f.sides {
            s.fba8 = 0;
        }
        if self.s(0).b3e == 1 || self.s(1).b3e == 1 {
            for s in &mut self.f.sides {
                s.x2ec0 = s.action as u8;
            }
        }
        for p in 0..2 {
            self.me(p).fc08 = 0;
        }
        for p in 0..2 {
            let s = self.s(p);
            if s.next == NONE || s.state != 0 {
                continue;
            }
            let st = self.state_of(s.next, p);
            if !matches!(s.was2.state, 7..=0xB | 0xF) && !rising(s.was2.state, s.was2.action, s.chr) {
                continue;
            }
            if (2..=3).contains(&st) || st == 0xE {
                self.me(p).fc08 = 1;
            }
        }
        for p in 0..2 {
            let t = self.throwable(p);
            self.me(p).h2a = u8::from(!t);
        }
        for p in 0..2 {
            self.throw_reach(p, g);
        }
        let (t0, t1) = (self.s(0).x2ee0, self.s(1).x2ee0);
        if t0 != NONE && t1 != NONE {
            // both throws reach: the higher bin [32] [0xE] wins, then the longer move ([64FAC0]), then a coin
            let (a, b) = (i32::from(self.b32_action(0xE, 0)), i32::from(self.b32_action(0xE, 1)));
            let (f0, f1) = (self.s(0).fac0, self.s(1).fac0);
            let w = if b < a || (a == b && f1 < f0) {
                0
            } else if a < b || f0 < f1 {
                1
            } else {
                usize::from(self.f.rand() & 1)
            };
            return self.throw_lands(w, g);
        }
        if t0 != NONE {
            return self.throw_lands(0, g);
        }
        if t1 != NONE {
            return self.throw_lands(1, g);
        }
        let (s0, s1) = (self.s(0), self.s(1));
        if (2..=3).contains(&s0.state) && (2..=3).contains(&s1.state) && s0.b3e == 1 && s1.b3e == 1 {
            // 0x2CB18C: both attacking; when both land (0x2CCB20 x2) the attack whose record's byte 0x1E is higher
            // takes the hit (0x2C03A8), equal both ([64FCA2] 1, 0x2CB3B8 unless a guard, then 0x2CD198 each)
            let (r0, r1) = (self.struck(0, g), self.struck(1, g));
            let rank = |a: &Self, p: usize| a.bin(p).attacks.get(usize::from(a.attack(p))).map_or(0, |t| t.r1e[0]);
            match (r0, r1) {
                (true, true) => match rank(self, 0).cmp(&rank(self, 1)) {
                    std::cmp::Ordering::Greater => self.reacts(0, g),
                    std::cmp::Ordering::Less => self.reacts(1, g),
                    std::cmp::Ordering::Equal => {
                        self.f.fca2 = 1;
                        for v in 0..2 {
                            if self.s(v).hit.state != 7 {
                                self.applied(v, g);
                            }
                        }
                        self.taken(0);
                        self.taken(1);
                    }
                },
                (true, false) => self.reacts(0, g),
                (false, true) => self.reacts(1, g),
                _ => {}
            }
            return;
        }
        for p in 0..2 {
            if self.hold(p, g) {
                return;
            }
        }
        // 0x2C1D58: an attack hit the foe
        for p in 0..2 {
            let s = self.s(p);
            if (2..=3).contains(&s.state) && s.b3e == 1 {
                if self.struck(p ^ 1, g) {
                    self.reacts(p ^ 1, g);
                }
                return;
            }
        }
        // 0x2C1DD8: an attack of state 0xE met a fighter on the ground (states 9..0xC; 0xD on 0x40..0x67 but
        // 0x50..0x57; state 3 with [64FB78])
        for p in 0..2 {
            let (s, v) = (self.s(p), self.s(p ^ 1));
            let down = match v.state {
                9..=0xC => true,
                0xD => (0x40..0x68).contains(&v.action) && !(0x50..0x58).contains(&v.action),
                3 => v.fb78 == 1,
                _ => false,
            };
            if s.state == 0xE && s.b3e == 1 && down {
                self.hit_down(p, g);
                return;
            }
        }
    }

    /// 0x2CD3C8: `p`'s attack hits `v` on the ground: the reaction from the attacker's bin [5] row (its attack's bin
    /// [4] byte 0x1C) by `v`'s way: standing low ([64FC60] 1) 6 / 7 from behind (0x2C0578; +0x45 0xA / 0xB, the attacker's
    /// +0x5E counted with +0x5D), else by +0x35 (3) and +0x47 1 / 2 (+1 / +2), `v` turned along its pelvis (0x531170 to
    /// 0x531B80, back with +0x35) in states 9..0xB / 0xD; the hit's record on the attacker; 0x17E / 0x17F low over the
    /// floor (0.4, [64B5D8]) fall into 0x15C / 0x15D (0x2BF908).
    fn hit_down(&mut self, p: usize, g: &Ground) {
        let v = p ^ 1;
        let s = self.s(v);
        let k = if s.fc60 == 1 {
            let k = if self.hit_from_behind(v) { 7 } else { 6 };
            if self.s(p).b5d == 1 {
                self.me(p).b5e = self.s(p).b5e.wrapping_add(1);
            }
            k
        } else {
            let k = if s.b35 == 1 { 3 } else { 0 }
                + match s.b47 {
                    1 => 1,
                    2 => 2,
                    _ => 0,
                };
            if matches!(s.state, 9..=0xB | 0xD) {
                let (pl, up) = (s.place[0], s.sk.up);
                let (mut dz, mut dx) = (pl[2] - up[2], pl[0] - up[0]);
                if s.b35 == 1 {
                    (dz, dx) = (-dz, -dx);
                }
                self.me(v).b14 = u32::from(atan2(-dz, dx));
            }
            k
        };
        let at = self.attack(p);
        let a = self.s(p).action;
        let m = self.me(p);
        (m.faa8, m.fc50, m.fae0) = (a, 0xFF, at);
        let d = self.bin(p);
        let row = d.b4.get(usize::from(at)).map_or(0, |r| r[0x1C]);
        let r = d.b5.get(usize::from(row) * 8 + k).copied().unwrap_or(0);
        let thrown = r >= 0x25D;
        let m = self.me(v);
        (m.b3b, m.action, m.b32, m.next) = (0, r, u8::from(thrown), NONE);
        let state = self.record16_now(v)[3];
        let m = self.me(v);
        (m.state, m.b3c, m.b5a, m.b46) = (state, 1, 1, 0);
        if k >= 6 {
            self.me(v).b45 = if k == 6 { 0xA } else { 0xB };
            let bin = if thrown { p } else { v };
            self.me(v).b46 = u8::from(self.record16(bin, r)[0xC] != 0xFF);
        }
        if (0x17E..0x180).contains(&r) && self.s(v).sk.joints[0][1] <= self.floor(v, g) + 0.4 {
            self.fall(if self.s(v).b45 == 0xA { 0x15C } else { 0x15D }, v);
        }
    }

    /// 0x2C1A68: `p` holding (state 5) against the foe's attack (states 2 / 3, +0x49 1) that met it (its +0x3E, or
    /// `p`'s +0x39 with the foe's +0x3E): the hold's answer (0x2C1700); a wrong hold under test 0x11 (not on 0x6C..0x71)
    /// fails (0xFFEB / 0xFFF5 by 0x2C20F0); the characters' own answers to the foe's 0x96..0x99 (0x5AC358 / 0x5AC390;
    /// Kasumi's 0x6A / 0x6B: 0x818B) and under test 0x16; a move id lands the hold (0x2CD6E8), 0xFFEB.. a miss of its
    /// kind (0x2C0C88) starts 0x5ACC60's action. Whether it was taken.
    fn hold(&mut self, p: usize, g: &Ground) -> bool {
        // 0x5AC358 / 0x5AC390: per character the answers to the foe's 0x96 / 0x98 and 0x97 / 0x99 (and under test 0x16)
        const ANSWER: [[u16; 25]; 2] = [
            [0x161, 0x190, 0x152, 0x159, 0x1A3, 0x16F, 0x14D, 0x181, 0x191, 0x18F, NONE, NONE, 0x166, 0x182, NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE, 0x1A5],
            [NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE, 0x193, NONE, NONE, NONE, 0x168, NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE, NONE, 0x1A7],
        ];
        // 0x5ACC60: the misses' actions by 0xFFEB..
        const MISSED: [u16; 21] = [0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xA9];
        let q = p ^ 1;
        let (me, foe) = (self.s(p), self.s(q));
        if me.state != 5 || !(2..=3).contains(&foe.state) || foe.b49 != 1 || !(me.b3e == 1 || (me.b39 == 1 && foe.b3e == 1)) {
            return false;
        }
        let holding = (0x6C..0x72).contains(&me.action);
        let answer = |k: usize| ANSWER[k].get(usize::from(me.chr)).copied().unwrap_or(NONE);
        let mut code = self.hold_answer(p);
        if code <= 0xFFEA && self.test(q, 0x11) && !holding {
            code = if miss_kind(code) { 0xFFEB } else { 0xFFF5 };
        }
        if code == NONE {
            return false;
        }
        if code > 0xFFEA {
            if me.chr == 5 && (0x6A..=0x6B).contains(&me.action) {
                code = 0x818B;
            } else if answer(0) != NONE && matches!(foe.action, 0x96 | 0x98) && holding {
                code = answer(0);
            } else if answer(1) != NONE && matches!(foe.action, 0x97 | 0x99) && holding {
                code = answer(1);
            }
        }
        if holding && self.test(q, 0x16) {
            let a = answer(usize::from(miss_kind(code)));
            if a != NONE {
                code = a;
            }
        }
        if code <= 0xFFEA {
            self.hold_lands(code, p, g);
            return true;
        }
        if code == NONE || !self.hold_fits(code, p) {
            return false;
        }
        self.set_action(MISSED.get(usize::from(code - 0xFFEB)).copied().unwrap_or(0), p, 0);
        self.me(p).b14 = foe.b18.wrapping_sub(0x8000) & 0xFFFF;
        true
    }

    /// 0x2C1700 / 0x2C17B8: the answer of `p`'s hold to the foe's attack: with a hold from the front (0x2C0578) or
    /// under the foe's test 2, the attack record's +0x18: a hold kind (0x2C1060) or 0xFFEB.. when it fits (0x2C0C88);
    /// else the same for the attack after it (0x2C4720; a kind then moves the foe on to its next action). 0xFFFF: none.
    fn hold_answer(&mut self, p: usize) -> u16 {
        let q = p ^ 1;
        let (me, foe) = (self.s(p), self.s(q));
        if me.state != 5 || !(2..=3).contains(&foe.state) || foe.b49 != 1 || (self.hit_from_behind(p) && !self.test(q, 2)) {
            return NONE;
        }
        let hold_of = |k: u8| self.bin(q).attacks.get(usize::from(k)).map_or(NONE, |r| r.hold as u16);
        let c = hold_of(self.attack(q));
        let r = if c <= 0xFFEA {
            self.hold_move(c, p)
        } else if c != NONE && self.hold_fits(c, p) {
            c
        } else {
            NONE
        };
        if r != NONE {
            return r;
        }
        let k = self.combo_attack(q);
        if k == 0xFF {
            return NONE;
        }
        let c = hold_of(k);
        if c > 0xFFEA {
            return c;
        }
        let r = self.hold_move(c, p);
        let foe = self.me(q);
        foe.action = foe.action.wrapping_add(1);
        r
    }

    /// 0x2C1060: the move of `p`'s hold for hold kind `c` (bin [3]: per hold record 6 kinds), else the other of 0x6E /
    /// 0x6F's when the human (+0) has no [48F9A2]. shortcut: the tag modes' side ([64E54D] 9 / 0xB / 0xD / 0xF:
    /// 0x203B68) are not ported.
    fn hold_move(&self, c: u16, p: usize) -> u16 {
        if c == 0xFF {
            return NONE;
        }
        let b = self.bin(p);
        let at = |i: u16| b.b3.get(usize::from(i) * 6 + usize::from(c)).copied().unwrap_or(NONE);
        let r = at(u16::from(self.attack(p)));
        let me = self.s(p);
        if r != NONE || self.s(if me.b0 == 0 { p ^ 1 } else { p }).f9a2 != 0 || !(0x6E..=0x6F).contains(&me.action) {
            return r;
        }
        at(self.record(p, me.action ^ 1)[3])
    }

    /// 0x2C0C88: whether miss `c` fits the foe's attack: its level (0x2BD860: 2 / 6 / 10 mid, 3 / 7 / 11 low, else
    /// high) and `c` (0xFFF5..: kinds 0 / 2 / 4, else 1 / 3 / 5) name a kind `p`'s hold has (0x2C1060).
    fn hold_fits(&self, c: u16, p: usize) -> bool {
        let q = p ^ 1;
        let level = self.bin(q).attacks.get(usize::from(self.attack(q))).map_or(0, |r| r.level);
        let h = if level < 12 {
            match level & 3 {
                2 => 1,
                3 => 2,
                _ => 0,
            }
        } else {
            0
        };
        self.hold_move(2 * h + u16::from(c <= 0xFFF4), p) != NONE
    }

    /// 0x2CD6E8: `p`'s hold `code` lands: the foe's [64FB10] (0x2C09A8); 0x8000 set: `p` alone goes into its action
    /// facing the camera's way; else the pair as a throw (0x2CE878's): the foe's side (0x2C13E0) on both, actions code /
    /// code + 1, the yaw the camera's, then placed (0x2BF4B0 by 0x2C0578); the HUD's CRITICAL HOLD
    /// ([64FB58]) and HI COUNTER HOLD / COUNTER HOLD (the foe's [64FB10] 1 / 2) on `p`'s side.
    fn hold_lands(&mut self, code: u16, p: usize, g: &Ground) {
        let q = p ^ 1;
        let t = self.hold_timing(p);
        self.me(q).sc.fb10 = t;
        if self.s(p).fb58 == 1 {
            self.f.msgs.hold(p);
        }
        match t {
            1 => self.f.msgs.counter(q, 6),
            2 => self.f.msgs.counter(q, 3),
            _ => {}
        }
        let cam = u32::from(self.f.e460);
        let yaw = if p == 0 { cam } else { cam.wrapping_sub(0x8000) & 0xFFFF };
        if code & 0x8000 != 0 {
            self.set_action(code & 0x7FFF, p, 0);
            self.me(p).b14 = yaw;
            return;
        }
        let side = self.hold_side(q);
        (self.me(q).b3a, self.me(p).b3a) = (side, side);
        (self.me(p).action, self.me(q).action) = (code, code.wrapping_add(1));
        if self.s(p).b32 == 0 {
            self.me(q).b32 = 1;
        }
        for i in [p, q] {
            let s = self.me(i);
            (s.b3b, s.next, s.b3c) = (0, NONE, 1);
        }
        self.me(p).state = self.state_of(code, p);
        self.me(q).state = self.state_of(code.wrapping_add(1), q);
        (self.me(p).b14, self.me(q).b14) = (yaw, yaw);
        let s = self.me(p);
        (s.b5e, s.b5f, s.b5d) = (0, 1, 1);
        let k = u8::from(self.hit_from_behind(q));
        self.throw_place(p, k, g);
        self.me(q).b5b = 0;
        self.f.x2eb2 = 1;
    }

    /// 0x2C09A8: how late `p` held (its hold 0x6C..0x71 a frame before): 1 within 3 frames of its frame data's first,
    /// 2 to 10, 3 later; 0 otherwise.
    fn hold_timing(&mut self, p: usize) -> u8 {
        let s = self.s(p);
        let mut t = i32::from(s.fac8);
        if s.state == 5 {
            self.frames_of(s.action, p);
            t -= i32::from(self.f.e51[0]);
        }
        if s.was.state != 5 || !(0x6C..0x72).contains(&s.was.action) {
            0
        } else if t < 4 {
            1
        } else if t <= 10 {
            2
        } else {
            3
        }
    }

    /// 0x2C13E0: the side the held foe `q` goes: its limbs' (0x2C14F0; both: its +0x3A, turned by 0x2C05E0; else
    /// swapped unless [64E440] 1), swapped for a kick hold (+0x18 1 / 3 / 5) and under test 0xA.
    fn hold_side(&mut self, q: usize) -> i8 {
        let v = self.limb_side(q);
        let mut side = if v == 2 {
            let b = self.s(q).b3a;
            if self.turned(q) {
                b ^ 1
            } else {
                b
            }
        } else if self.s(q).sc.e440 == 1 {
            v
        } else {
            v ^ 1
        };
        let h = self.bin(q).attacks.get(usize::from(self.attack(q))).map_or(0, |r| r.hold as u16);
        if matches!(h, 1 | 3 | 5) {
            side ^= 1;
        }
        if self.test(q, 0xA) {
            side ^= 1;
        }
        side
    }

    /// 0x2C14F0: the limb `q` attacks with (0x2C1600 on its hit parts 0x48C250: 0 the first of a pair, 1 the second, 2
    /// both / none): arms (5 / 0xB, 4 / 0xA, 8 / 0xE) for a punch hold kind, legs (3 / 9, 7 / 0xD, 6 / 0xC) for a
    /// kick; 2 for others.
    fn limb_side(&self, q: usize) -> i8 {
        let h = self.bin(q).attacks.get(usize::from(self.attack(q))).map_or(0, |r| r.hold as u16);
        if h >= 6 {
            return 2;
        }
        let hp = self.s(q).sc.hp19;
        let pairs = if h % 2 == 0 { [(5, 0xB), (4, 0xA), (8, 0xE)] } else { [(3, 9), (7, 0xD), (6, 0xC)] };
        pairs
            .iter()
            .map(|&(a, b): &(usize, usize)| match (hp[a][0] != 0, hp[b][0] != 0) {
                (true, false) => 0,
                (false, true) => 1,
                _ => 2,
            })
            .find(|&r| r != 2)
            .unwrap_or(2)
    }

    /// 0x2CEDD0: whether `p` may be thrown now (after 0x2C5EA8 sets +0x65).
    fn throwable(&mut self, p: usize) -> bool {
        self.late_frames(p);
        let s = self.s(p);
        if !(s.b4b == 0 || s.b4b == 2) || s.fb90 != 0 {
            return false;
        }
        let st = s.state;
        if (st == 0 && s.fc08 == 0) || st == 5 || st == 0x10 {
            return true;
        }
        if (2..=3).contains(&st) || st == 0xE {
            if s.b39 == 2 && s.next == NONE {
                return true;
            }
            if s.b39 == 0 && s.fb78 == 0 && (s.b65 == 1 || self.foe_throw_listed(p ^ 1)) {
                return true;
            }
        }
        if st == 1 && (s.b42 == 0 || (s.b42 == 3 && !(0x30..0x40).contains(&s.action))) {
            return true;
        }
        if matches!(st, 7..=9) && s.b48 == 1 || st == 8 && s.health == 0 {
            return true;
        }
        if (0xA..=0xB).contains(&st) && s.b32 == 1 && self.thrown_listed(p, s.action) {
            return true;
        }
        st == 0xD && !rising(st, s.action, s.chr) && !(0x40..0x68).contains(&s.action)
    }

    /// 0x2C5EA8: in states 2 / 3 / 0xE, +0x65 by the move's entry in 0x5AC138 (1 while [64FAC8] has not passed its
    /// frames).
    fn late_frames(&mut self, p: usize) {
        let s = self.s(p);
        if !((2..=3).contains(&s.state) || s.state == 0xE) {
            return;
        }
        if let Some(&(_, _, n)) = self.c.hits.late.iter().find(|e| e.0 == s.chr && e.1 == s.action) {
            self.me(p).b65 = u8::from(u16::from(n) >= s.fac8);
        }
    }

    /// 0x2C5E28: `p` throwing (state 0x10) with a move of 0x5AC120.
    fn foe_throw_listed(&self, p: usize) -> bool {
        let s = self.s(p);
        s.state == 0x10 && self.c.hits.throws.iter().any(|&(c, a)| c == s.chr && a == s.action)
    }

    /// 0x2C5930: action `a` on the foe's character's list 0x5AC460.
    fn thrown_listed(&self, p: usize, a: u16) -> bool {
        self.c.hits.thrown.get(usize::from(self.s(p ^ 1).chr)).is_some_and(|l| l.contains(&a))
    }

    /// 0x2C1258: where `p` stands from the foe's facing (0 front, 1 back, 2 / 3 the sides; + 4 with the foe's +0x35
    /// 1, front and back swapped).
    fn around(&self, p: usize) -> u8 {
        let d = self.s(p).b1c.wrapping_sub(self.s(p ^ 1).b1c) & 0xFFFF;
        let mut r = match d {
            0x2001..=0x5FFF => 2,
            0x6000..=0xA000 => 1,
            0xA001..=0xDFFF => 3,
            _ => 0,
        };
        if self.s(p ^ 1).b35 == 1 {
            if r < 2 {
                r ^= 1;
            }
            r += 4;
        }
        r
    }

    /// 0x2CF490: `p`'s throw this frame (state 0x10, +0x39 1): its kind [652ED8] (0x2CEFF0) and action [652EE0]
    /// (bin [32]), else none.
    fn throw_reach(&mut self, p: usize, g: &Ground) {
        let s = self.s(p);
        let (k, a) = if s.state == 0x10 && s.b39 == 1 {
            let k = self.throw_kind_at(p, g);
            (k, self.b32_action(k, p))
        } else {
            (NONE, NONE)
        };
        let m = self.me(p);
        (m.x2ed8, m.x2ee0) = (k, a);
    }

    /// 0x2CEFF0: whether `p`'s throw reaches the foe (range bin [32] [0x10] / 100, the foe in front within it and half
    /// a unit aside; [4FADC8 + 0x24] the farthest it went) and which of its 17 actions it takes (none: 0xFFFF).
    fn throw_kind_at(&mut self, p: usize, g: &Ground) -> u16 {
        let q = p ^ 1;
        let (me, foe) = (self.s(p), self.s(q));
        let mut range = f32::from(self.b32_action(0x10, p)) / 100.0;
        if range <= 0.0 {
            // [64B5F0]
            range = 1.2;
        }
        // (soft doubles: 0x3A37F0 adds)
        let more = |r: f32, k: f64| (f64::from(r) + k) as f32;
        if foe.state == 5 {
            range = more(range, self.c.hits.range_scale[0]);
        }
        if foe.state == 0xC {
            match self.around(p) {
                1 | 5 => range = more(range, 0.5),
                0 | 4 => range = more(range, self.c.hits.range_scale[1]),
                _ => {}
            }
        }
        let (a, b) = (me.place[0], foe.place[0]);
        let (dz, dx) = (b[2] - a[2], b[0] - a[0]);
        let mut yaw = me.b18.wrapping_add(0x4000) as i32;
        if me.chr == 6 && me.action == 0x10D {
            yaw = if me.sc.e440 == 1 { me.b18.wrapping_add(0x8000) as i32 } else { me.b18 as i32 };
        }
        let ahead = cos16(yaw) * dz + sin16(yaw) * dx;
        let aside = -sin16(yaw) * dz + cos16(yaw) * dx;
        let miss = ahead < 0.0 || range < ahead || aside < -0.5 || aside > 0.5;
        let (k, x) = (me.pos, me.x770);
        let went = ((k[0] - x[0]) * (k[0] - x[0]) + (k[2] - x[2]) * (k[2] - x[2])).sqrt() + range;
        if me.h24 < went {
            self.me(p).h24 = went;
        }
        if miss {
            return NONE;
        }
        if self.throwable(q) {
            let side = self.facing_of(q);
            self.me(q).x2ec8 = u8::from(side);
            let x2e78 = self.s(q).x2e78;
            self.me(q).x2ed0 = x2e78;
            return 2 * u16::from(side) + 4 * u16::from(foe.b34 != 0) + u16::from(self.ground_throw(p) != 0);
        }
        let fs = self.s(q);
        if fs.state == 0xC || fs.fb60 == 1 || (fs.state == 0xF && fs.b48 == 1) {
            return self.c.hits.down_kinds.get(usize::from(self.around(p))).copied().unwrap_or(NONE);
        }
        // Gen Fu's 0x10D catches a foe in states 0xA / 0xB 0.5 to 2.0 over its floor (0x2A02F0): kind 0
        let over = fs.place[0][1] - self.floor(q, g);
        if me.chr == 6 && me.action == 0x10D && (0xA..=0xB).contains(&fs.state) && (0.5..2.0).contains(&over) {
            return 0;
        }
        NONE
    }

    /// 0x2C0DE0: which side of `p` the foe throws from (0x2BED70: the foe's yaw against `p`'s facing; kind 1 in the
    /// guard / hit states (0x2C25F0); Ryu facing back the other way round).
    fn facing_of(&mut self, p: usize) -> bool {
        let yaw = self.s(p).b1c.wrapping_sub(self.s(p ^ 1).b18).wrapping_add(0x8000);
        let s = self.s(p);
        if (7..=0xB).contains(&s.state) || s.state == 0xF {
            self.bedc0(p, yaw, 1)
        } else if !self.faces_back(p) {
            self.bedc0(p, yaw, 0)
        } else {
            !self.bedc0(p, yaw, 1)
        }
    }

    /// 0x2C0A78: whether `p`'s throw catches the foe mid-move (1: the foe throwing in state 5 or rising (state 0xD
    /// 0xC3..0xC5), 2: in state 0x10, both before +0x39 2); shortcut: modes [64E2E2] 7 / 0xB with [651318] set
    /// (not VERSUS) are not ported.
    fn ground_throw(&self, p: usize) -> u8 {
        let foe = self.s(p ^ 1);
        match foe.state {
            5 if foe.b39 < 2 => 1,
            0x10 if foe.b39 < 2 => 2,
            0xD if (0xC3..=0xC5).contains(&foe.action) => 1,
            _ => 0,
        }
    }
}

impl Ac<'_> {
    /// 0x2CF568: `p`'s throw lands: the foe's [64FB10] (0x2C0A78), the throw set on both (0x2CE878, on a downed foe
    /// ([652ED8] 8 and over) 0x2CE9E8), [64FCD0] = [64FC00] set. shortcut: the tag throws ([652EE0] 0xFFFB..0xFFFE:
    /// 0x2C38E8 / 0x2C3D18) are not ported. The HUD's HI COUNTER THROW / COUNTER THROW (the foe's [64FB10] 1 / 2) on
    /// `p`'s side.
    fn throw_lands(&mut self, p: usize, g: &Ground) {
        let k = self.ground_throw(p);
        self.me(p ^ 1).sc.fb10 = k;
        match k {
            1 => self.f.msgs.counter(p ^ 1, 5),
            2 => self.f.msgs.counter(p ^ 1, 2),
            _ => {}
        }
        let s = self.s(p);
        self.throw_set(s.x2ee0, p, s.x2ed8 >= 8, g);
        let s = self.me(p);
        s.fcd0 = u8::from(s.fc00 != 0);
    }

    /// 0x2CE878 / 0x2CE9E8 (`downed`): throw `a` on both (the foe a + 1, thrown unless `p` is), their states, the side
    /// the foe goes (+0x3A: by its [652EC8] / [652ED0]; Gen Fu's 0x12D (0x2C0980) by the yaws; downed by 0x2C1258),
    /// the yaw +0x14 shared, +0x5F / +0x5D 1, +0x5E 0, the foe's +0x5B 0, [652EB2] 1; then the pair placed (0x2BF4B0).
    fn throw_set(&mut self, a: u16, p: usize, downed: bool, g: &Ground) {
        let q = p ^ 1;
        self.throw_pair(a, p);
        let k;
        if downed {
            k = self.around(p);
            match k & 3 {
                2 => self.me(q).b3a = 1,
                3 => self.me(q).b3a = 0,
                _ => {}
            }
            self.me(p).b14 = self.s(q).b14;
            self.me(p).b3a = self.s(q).b3a;
        } else {
            let (me, foe) = (self.s(p), self.s(q));
            if me.chr == 6 && me.action == 0x12D {
                let back = me.b1c.wrapping_sub(foe.b1c) & 0xFFFF > 0x7FFF;
                self.me(q).b3a = i8::from(!back);
                k = if back { 3 } else { 2 };
                self.me(p).b14 = foe.b1c.wrapping_add(0x8000);
            } else {
                k = foe.x2ec8;
                self.me(p).b14 = me.b18;
                if foe.x2ed0 == 1 {
                    self.me(q).b3a ^= 1;
                }
            }
            self.me(p).b3a = self.s(q).b3a;
            self.me(q).b14 = self.s(p).b14;
        }
        let s = self.me(p);
        (s.b5f, s.b5d, s.b5e) = (1, 1, 0);
        self.throw_place(p, k, g);
        self.me(q).b5b = 0;
        self.f.x2eb2 = 1;
    }

    /// 0x2CE878's and 0x2CEB08's start: action `a` for `p`, a + 1 for the foe (thrown unless `p` is), +0x3B 0, no next
    /// action, "a move starts", their states.
    fn throw_pair(&mut self, a: u16, p: usize) {
        let q = p ^ 1;
        (self.me(p).action, self.me(q).action) = (a, a.wrapping_add(1));
        if self.s(p).b32 == 0 {
            self.me(q).b32 = 1;
        }
        for i in [p, q] {
            let s = self.me(i);
            (s.b3b, s.next, s.b3c) = (0, NONE, 1);
        }
        self.me(p).state = self.state_of(a, p);
        self.me(q).state = self.state_of(a.wrapping_add(1), q);
    }

    /// 0x2CEB08: a throw's next step: `p`'s next action on both (0x2CE878's start), the walls (0x2BF3A8), the foe's
    /// +0x5B 0, [652EB2] 1; without test 6 the foe's [64FB10] 0.
    pub(super) fn throw_next(&mut self, p: usize, g: &Ground) {
        let q = p ^ 1;
        self.throw_pair(self.s(p).next, p);
        self.throw_walls(p, g);
        self.me(q).b5b = 0;
        self.f.x2eb2 = 1;
        if !self.test(p, 6) {
            self.me(q).sc.fb10 = 0;
        }
    }

    /// 0x2BF3A8: the walls of the pair: [64FC10] / [64FC78] of both cleared; unless the throw turns into a wall throw
    /// (0x2B8EA0 kind 0) a wall behind the foe (0x2B98E0) with [64FC78] and test 0xE sets the foe's [64FB98] /
    /// [64FBB0], else changes the throw by it (0x2BEF30).
    fn throw_walls(&mut self, p: usize, g: &Ground) {
        let q = p ^ 1;
        for i in [p, q] {
            let s = self.me(i);
            (s.fc10, s.fc78) = (0, 0);
        }
        if self.wall_throw_start(p, g) {
            return;
        }
        let dist = self.wall_behind(q, g);
        if self.s(q).fc10 != 1 {
            return;
        }
        if self.s(q).fc78 == 1 && self.test(q, 0xE) {
            let s = self.me(q);
            (s.fb98, s.fbb0) = (1, 1);
            return;
        }
        self.wall_throw_set(p, dist);
    }

    /// 0x2B98E0: the wall behind thrown `q` when its throw / hold record (0x2BFCA8) has byte 0xD: a ray from `q` the
    /// record's reach (+0x10) along the thrower's +0x18 + 0x4000 + the record's turn (+0x14, negated with `q`'s +0x3A
    /// 1), half width 0x1555, mode 2, in a cone 0x1555 ([64FC40] 0), else 0x2AAA ([64FC40] 1 / 2 by its side): the wall
    /// kept as wall_hit keeps it, [64FC30] the way + the turn; on the stages 1, 8, 0xF, 0x10, 0x1A, 0x22 and 0x23 a
    /// straight wall of kind 0xC / 0xD / 0x18 sets [64FC78]. Its distance (0: none). shortcut: the stage objects first
    /// (0x3066E8: stages 1, 13, 15, 19, 34, 41, 42) are not ported, like wall_hit's.
    fn wall_behind(&mut self, q: usize, g: &Ground) -> f32 {
        const WALLS: [u32; 9] = [0xA, 0xB, 0xC, 0xD, 0x10, 0x11, 0x14, 0x15, 0x18];
        let s = self.me(q);
        (s.fc10, s.fc78) = (0, 0);
        let r = self.thrown_rec(q);
        if r[0xD] == 0 {
            return 0.0;
        }
        let reach = f32::from_le_bytes([r[0x10], r[0x11], r[0x12], r[0x13]]);
        let mut turn = u32::from_le_bytes([r[0x14], r[0x15], r[0x16], r[0x17]]);
        let s = self.s(q);
        if s.b3a == 1 {
            turn = turn.wrapping_neg();
        }
        let way = self.s(q ^ 1).b18.wrapping_add(0x4000).wrapping_add(turn);
        let (x, z) = (s.pos[0], s.pos[2]);
        let mut w = g.ray((reach, 0x1555, 0x1555), x, z, way, 2);
        if WALLS.contains(&w.kind) {
            self.me(q).fc40 = 0;
        } else {
            w = g.ray((reach, 0x1555, 0x2AAA), x, z, way, 2);
            if WALLS.contains(&w.kind) {
                self.me(q).fc40 = if w.off & 0xFFFF > 0x7FFF { 2 } else { 1 };
            }
        }
        if !WALLS.contains(&w.kind) {
            return 0.0;
        }
        let m = self.me(q);
        m.x750 = [x + sin16(w.angle as i32) * w.dist, 0.0, z + cos16(w.angle as i32) * w.dist];
        (m.fc18, m.fc20, m.fc28, m.fc30, m.fc38, m.fc10) = (w.angle.wrapping_sub(w.off) & 0xFFFF, w.dist, w.kind as u8, w.angle.wrapping_add(turn), -1, 1);
        if matches!(w.kind, 0xC | 0xD | 0x18) && m.fc40 == 0 && matches!(self.f.e2e0, 1 | 8 | 0xF | 0x10 | 0x1A | 0x22 | 0x23) {
            self.me(q).fc78 = 1;
        }
        w.dist
    }

    /// 0x2BEF30: `p`'s throw by the wall `dist` behind the foe: the first wall throw record (0x5AB7D8) of `p`'s
    /// character and action within its farthest distance, and with a place only when the foe's wall is straight on
    /// ([64FC40] 0) and holds it (0x2BBF60), changes both actions (new, new + 1); none: the foe's [64FC10] 0. With a
    /// place the pair moves so the foe stands that far from the wall (0x2BB950 true: [64FBE0] 1 and Leon's 0x132 off
    /// the stages that hold (0x2BD690) 0x12E; else the wall's place snapped by the stage (0x2B7938)), turned round the
    /// foe to [64FC30]; both [64FCB0] 1, the foe's [64FC10] 0 and [64FBE8] 1. The foe's [64FBE0] 0 first, its [64FC48]
    /// the record.
    fn wall_throw_set(&mut self, p: usize, dist: f32) {
        let q = p ^ 1;
        self.me(q).fbe0 = 0;
        let (me, foe) = (self.s(p), self.s(q));
        let found = self
            .c
            .hits
            .wall_throws
            .iter()
            .position(|&(chr, a, _, far, place, _)| chr == me.chr && a == me.action && (far == 0.0 || dist <= far) && (place == 0.0 || foe.fc40 == 0 && Self::wall_holds(foe.fc28, self.f.e2e0)));
        let Some(i) = found else {
            self.me(q).fc10 = 0;
            return;
        };
        let (_, _, new, _, place, _) = self.c.hits.wall_throws[i];
        (self.me(p).action, self.me(q).action) = (new, new.wrapping_add(1));
        if place != 0.0 {
            let foe = self.s(q);
            let (dx, dz) = (foe.pos[0] - foe.x750[0], foe.pos[2] - foe.x750[2]);
            let len = (dx * dx + dz * dz).sqrt();
            let (mut ox, mut oz) = (dx * place / len, dz * place / len);
            if self.wall_holds_foe(q) {
                self.me(q).fbe0 = 1;
                if self.s(p).chr == 1 && self.s(p).action == 0x132 && !self.stage_holds(q) {
                    self.me(p).action = 0x12E;
                }
            } else {
                self.wall_snap(q);
            }
            let foe = self.s(q);
            (ox, oz) = (ox + (foe.x750[0] - foe.pos[0]), oz + (foe.x750[2] - foe.pos[2]));
            let turn = ((foe.fc30.wrapping_sub(foe.b14.wrapping_add(0x4000)).wrapping_sub(0x8000) & 0xFFFF) as i32 - 0x8000) as u32;
            let m = self.me(p);
            (m.pos[0], m.pos[2]) = (m.pos[0] + ox, m.pos[2] + oz);
            let f = self.me(q);
            (f.pos[0], f.pos[2]) = (f.pos[0] + ox, f.pos[2] + oz);
            let at = f.pos;
            let me = self.s(p);
            let rel = [me.pos[0] - at[0], me.pos[1] - at[1], me.pos[2] - at[2]];
            let (sn, cs) = (sin16(turn as i32), cos16(turn as i32));
            for i in [p, q] {
                let s = self.me(i);
                (s.b14, s.b18, s.b1c) = (s.b14.wrapping_add(turn) & 0xFFFF, s.b18.wrapping_add(turn) & 0xFFFF, s.b1c.wrapping_add(turn) & 0xFFFF);
                s.sc.fcb0 = 1;
            }
            self.me(p).pos = [at[0] + (rel[0] * cs + rel[2] * sn), at[1] + rel[1], at[2] + (-rel[0] * sn + rel[2] * cs)];
            let f = self.me(q);
            (f.fc10, f.fbe8) = (0, 1);
        }
        self.me(q).fc48 = self.c.hits.wall_throws_at + 0x14 * i as u32;
    }

    /// 0x2BA150 (thrown `p` with a wall, [64FC10]): until the move's frames ([64E518], 0x2C07F8) run out from [64FAC0], the pair
    /// turns round its middle by an even share of the way left to face the wall ([64FC30]'s: from the middle to the
    /// wall's place 0x5AE750, less the foe's +0x14 + 0x4000 + the record's turn (+0x14, negated with +0x440 not 1)),
    /// the camera with it (0x21F110 unless [64EF60]: the middle and the step, the stage turned by 0x227C40).
    /// shortcut: with the foe's [64FC00] 1 (tag) the camera's 0x23FCF8 is not ported; port with tag.
    pub(super) fn wall_turn(&mut self, p: usize) {
        let q = p ^ 1;
        let h = self.f.e51[4];
        if h == 0 || h < self.s(p).fac0 {
            return;
        }
        let r = self.thrown_rec(p);
        let mut turn = u32::from_le_bytes([r[0x14], r[0x15], r[0x16], r[0x17]]);
        let (me, foe) = (self.s(p), self.s(q));
        if me.sc.e440 != 1 {
            turn = turn.wrapping_neg();
        }
        let mid: [f32; 3] = std::array::from_fn(|i| (foe.pos[i] + me.pos[i]) * 0.5);
        let at = u32::from(atan2(me.x750[0] - mid[0], me.x750[2] - mid[2]));
        let left = ((at.wrapping_sub(foe.b14.wrapping_add(turn.wrapping_add(0x4000))).wrapping_sub(0x8000) & 0xFFFF) as i32) - 0x8000;
        let step = left / (i32::from(h) - i32::from(me.fac0) + 1);
        let (sn, cs) = (sin16(step), cos16(step));
        for i in [p, q] {
            let s = self.me(i);
            let rel = [s.pos[0] - mid[0], s.pos[1] - mid[1], s.pos[2] - mid[2]];
            s.pos = [rel[0] * cs + rel[2] * sn + mid[0], rel[1] + mid[1], -rel[0] * sn + rel[2] * cs + mid[2]];
            (s.b14, s.b18, s.b1c) = (s.b14.wrapping_add(step as u32) & 0xFFFF, s.b18.wrapping_add(step as u32) & 0xFFFF, s.b1c.wrapping_add(step as u32) & 0xFFFF);
        }
        if self.f.ef60 == 0 && self.s(q).fc00 != 1 {
            let k = &mut self.f.cam;
            (k.x2a60, k.x2a70, k.x2a74) = (mid, step, 1);
        }
    }

    /// 0x2BF4B0: the pair of throw / hold `p` set: Gen Fu's 0x12D clears the foe's [64FBB0] / +0x40 ([64FBCA] /
    /// [64FBEA] -1), [64FBE0] / [64FBE8] cleared, the walls (0x2BF3A8), then `p` placed from the foe at the distance of
    /// its record (bin [6] in state 4, else [7]) along -(the foe's +0x14 + 0x5ACC40[`k`]).
    fn throw_place(&mut self, p: usize, k: u8, g: &Ground) {
        const TURN: [u32; 8] = [0, 0, 0x4000, 0xC000, 0, 0, 0xC000, 0x4000];
        let q = p ^ 1;
        if self.s(p).chr == 6 && self.s(p).action == 0x12D {
            (self.f.fbea, self.f.fbca) = (-1, -1);
            let foe = self.me(q);
            (foe.fbb0, foe.b40) = (0, 0);
        }
        for i in [p, q] {
            let s = self.me(i);
            (s.fbe0, s.fbe8) = (0, 0);
        }
        self.throw_walls(p, g);
        let src = if self.s(p).b32 != 0 { q } else { p };
        let b = self.bin(src);
        let recs = if self.s(p).state == 4 { &b.throws } else { &b.holds };
        let r = recs.get(usize::from(self.attack(src))).copied().unwrap_or_default();
        let dist = f32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        let foe = self.s(q);
        let ang = foe.b14.wrapping_add(TURN[usize::from(k & 7)]).wrapping_neg() & 0xFFFF;
        let (c, s) = (cos16(ang as i32) * dist, sin16(ang as i32) * dist);
        let m = self.me(p);
        (m.pos[0], m.pos[2]) = (foe.pos[0] - c, foe.pos[2] - s);
    }

    /// 0x2CD378: `v` takes the reaction a hit set up: applied (0x2CB3B8) unless it is a guard (state 7), then taken
    /// over (0x2CD198).
    fn reacts(&mut self, v: usize, g: &Ground) {
        if self.s(v).hit.state != 7 {
            self.applied(v, g);
        }
        self.taken(v);
    }

    /// 0x29E590 and 0x2CC490: test whether the pending launch would cross
    /// a drop before choosing the animation. The yaw stays the attack's.
    fn launch_over_edge(&mut self, v: usize, g: &Ground) {
        let s = self.s(v);
        let h = s.hit;
        let q = v ^ 1;
        let bin = if h.action < 0x25D { v } else { q };
        let key = self.record16(bin, h.action)[0xC];
        let data = &self.c.hits;
        let Some(&(pitch, speed, kind)) = data.falls.get(usize::from(key)) else { return };
        let Some(&[gravity, _, drag, _]) = data.fall_kinds.get(usize::from(kind)) else { return };
        let at = self.bin(q).attacks.get(usize::from(self.s(q).fae0)).map_or(0, |a| a.r1e[3]);
        let (dp, sp) = data.turns.get(usize::from(at)).and_then(|t| t.get(usize::from(h.b45))).copied().unwrap_or_default();
        let a = pitch.wrapping_add(dp);
        let behind = matches!(h.b45, 1 | 4 | 6 | 9 | 0xB);
        let yaw = h.b14.wrapping_add(if behind { 0 } else { 0x8000 });
        let [x, y, z] = s.place[0];
        let (k, dist) = g.first_hit(x, z, yaw.wrapping_add(0x4000), 0);
        if k != 0xE || (a.wrapping_add(0x4000) as u16) > 0x8000 {
            return;
        }
        let speed = speed * sp * data.speeds.get(usize::from(s.chr)).copied().unwrap_or_default();
        let vy = sin16(a) * speed;
        let height = y - self.floor(v, g);
        let frames = if gravity == 0.0 { -(height / vy) } else { ((vy + (vy * vy + 2.0 * gravity * height).sqrt()) / gravity).ceil() };
        let time = if frames <= 0.0 {
            0.0
        } else if drag == 1.0 {
            frames
        } else if drag > 0.0 {
            (drag.powf(frames - 1.0) - 1.0 / drag) / drag.ln()
        } else {
            0.0
        };
        if dist - 0.5 > cos16(a) * speed * time {
            return;
        }
        let kind = if (0x2001..0x6000).contains(&(pitch as u16)) { 4 } else { 3 };
        let reaction = self.wall_reaction_for(kind, h.b45, h.b36);
        let action = self.sided(reaction, v);
        self.set_up(action, v);
        let m = self.me(v);
        m.hit.b14 = h.b14;
        m.fca8 = 1;
    }

    /// 0x2CB3B8: a hit's reaction applied to `v`: its damage (0x2C02D8 scaled by 0x2CDBD0), the reactions a combo, a
    /// wall or a K.O. turn it into, the combo's counters [64FB28..] and the attacker's +0x5A..+0x5F.
    fn applied(&mut self, v: usize, g: &Ground) {
        let q = v ^ 1;
        // shortcut: the modes [64E2E2] 7 / 0xB (0x2CB444: their reactions by [64FB18]) are not ported
        // the attacker's [64FB08], the victim's [652EA8]
        if self.s(q).fb08 == 1 && self.s(v).hit.b3c == 1 {
            if self.close(q, false) {
                self.me(v).x2ea8 = 1;
            }
            self.me(q).fb08 = 0;
        }
        let dmg = (self.attack_damage(q) as f32 * self.scale(v, false)) as i32 as u16;
        // 0x2CB564: a victim upside down (+0x36 1) whose reaction launches it (+0x46; 0x2A1BA8: the launch's speed by
        // the record's byte 0xC, 0x531C70) takes 0x168 for 0x192..0x1A3, 0x16A from 0.1 ([64B5C8]) unless the
        // attacker's +0x4E is 3, else 0x166; one more from behind
        let s = self.s(v);
        if s.b36 == 1 && s.hit.b46 != 0 {
            let a = s.hit.action;
            let bin = if a < 0x25D { v } else { q };
            let k = self.record16(bin, a)[0xC];
            let speed = self.c.hits.falls.get(usize::from(k)).map_or(0.0, |f| f.1);
            let base = if (0x192..0x1A4).contains(&a) {
                0x168
            } else if f32::from_bits(0x3DCC_CCCD) <= speed && self.s(q).b4e != 3 {
                0x16A
            } else {
                0x166
            };
            let a = self.sided(base + u16::from(matches!(s.hit.b45, 1 | 4 | 6 | 9 | 0xB)), v);
            self.set_up(a, v);
        }
        let a = self.s(v).hit.action;
        if self.s(v).was.b46 == 0 && (a == 0x1B6 || a == 0x1B7) {
            let a = self.sided(a + 2, v);
            self.set_up(a, v);
        }
        let s = self.s(v);
        if (s.fb28 != 0 || s.fb18 == 1) && s.hit.state != 8 && !self.knocks(v, s.hit.action) {
            let a = self.blown(v, 1);
            let a = self.sided(a, v);
            self.set_up(a, v);
        }
        // 0x2CB7B8: with [64FB28] 0 on a danger floor (0x2B97A0: the floor 5 / 6) a reaction 0x32..0x8B (the group's
        // sided, else the one set up) takes its 0x5A later one
        let s = self.s(v);
        if s.fb28 == 0 && matches!(g.floor(self.f.e2e0, s.pos[0], s.pos[2]), 5 | 6) {
            let (group, set) = (self.reaction_of(v), self.s(v).hit.action);
            if (0x32..0x8C).contains(&group) {
                let a = self.sided(group + 0x5A, v);
                self.set_up(a, v);
            } else if (0x32..0x8C).contains(&set) {
                self.set_up(set + 0x5A, v);
            }
        }
        let mut wall = (false, false);
        if self.s(v).fb90 == 0 {
            if let Some(r) = self.blow(q) {
                let k = self.s(v).hit.b45;
                if r[0xD] == 0 || r[0xD] == 1 && (matches!(k, 3 | 4 | 8..=11) || dmg >= self.s(v).health) {
                    self.me(v).fc10 = 0;
                    self.wall_hit(v, q, r, g);
                }
            }
        }
        let s = self.s(v);
        if s.b4b == 0 && s.fba8 != 2 && self.is_hit(v) {
            let w = g.ray((1.0, 0xAAA, 0x1555), s.pos[0], s.pos[2], self.s(q).b18.wrapping_add(0x4000), 1);
            match w.kind {
                0xA..=0xD | 0x10 | 0x11 | 0x14 | 0x15 | 0x18 => self.f.cam.shake(8),
                0xE => {
                    wall = (true, true);
                    let a = self.danger_reaction(v);
                    self.set_up(a, v);
                }
                _ => {}
            }
        }
        let s = self.s(v);
        if s.fba8 == 0 && s.health <= dmg {
            self.knocked_out(v);
        }
        if self.s(v).hit.state == 8 {
            let s = self.me(v);
            if s.fb28 != 0 {
                s.fb30 = s.fb30.wrapping_add(dmg);
            } else {
                (s.fb28, s.fb38, s.fb30, s.fb48, s.fb20) = (1, s.health, dmg, 0xFF, s.fb18);
                s.fb40 = match s.fb18 {
                    1 => 0x3C,
                    2 => 0x28,
                    _ if wall.1 => dmg.wrapping_add(0x14),
                    _ => 0x28,
                };
            }
        }
        if self.s(v).hit.state == 8 {
            let (s, fae0) = (self.s(v), self.s(q).fae0);
            if s.health != 0 && (s.fb40 < s.fb30 || fae0 == s.fb48) {
                self.combo_reaction(v, wall.0);
            } else {
                self.me(v).fb50 = u32::from(self.knocks(v, s.hit.action));
                self.me(v).fb48 = fae0;
            }
        }
        self.me(v).hit.b36 = self.s(v).b36;
        if self.f.e2e0 == 21 && self.s(v).fba8 != 2 && self.s(v).hit.b46 != 0 {
            self.launch_over_edge(v, g);
        }
        let s = self.me(v);
        (s.b5b, s.b5a) = (0, 1);
        self.me(q).fae8 = 1;
        let (a, s) = (self.s(q), self.s(v));
        if a.b5d == 1 {
            if s.b48 == 1 {
                if a.fa90 == 1 {
                    self.me(q).b5e = a.b5e.wrapping_add(1);
                } else {
                    (self.me(q).b5e, self.me(q).b5f) = (1, 1);
                }
            } else {
                self.me(q).b5e = a.b5e.wrapping_add(1);
            }
        } else {
            let a = self.me(q);
            (a.b5e, a.b5f, a.b5d) = (1, 1, 1);
        }
        if self.s(q).fc50 != 0xFF {
            self.me(q).b5e = self.s(q).b5e.wrapping_add(1);
        }
        if self.s(q).b5f == 1 {
            self.me(v).fb20 = self.s(v).fb18;
        }
        // the HUD's texts on the attacker's side: CLOSE HIT ([64FCC0]), the counters by [64FB18] (0: a blow of kind
        // 10 / 11 but [652EB0] 2; 1 HI COUNTER BLOW; 3 none), CRITICAL HIT (a reaction in state 8)
        let s = self.s(v);
        if s.fcc0 == 1 {
            self.f.msgs.close(v);
        }
        match s.fb18 {
            1 => self.f.msgs.counter(v, 4),
            0 if !((10..12).contains(&s.hit.b45) && s.x2eb0 != 2) => {}
            3 => {}
            _ => self.f.msgs.counter(v, 1),
        }
        if s.hit.state == 8 {
            self.f.msgs.critical(v);
        }
    }

    /// 0x2CB8CC (in 0x2CB3B8): a blow's way (from 0.3 [64B5CC] behind `v`, the attacker's +0x18 + 0x4000, a half turn
    /// more for kind 2 on a +0x4B 3; its reach +4, 2.5 at most with [64FCA2], + 0.3) into a wall (0x307290 mode 1 in a
    /// cone 0x11C7, else 0x31C7: [64FC40 + v] 0 / 1 / 2 by which and its side): the wall kept (0x5AE750 + 16v where it
    /// is met, [64FC18 + 4v] its way, [64FC20 + 4v], [64FC28 + v], [64FC38 + 4v] -1, [64FC10 + v] 1) and the reaction
    /// 0x5AAE10's by the blow's kind (+0xC) and a hit from behind (0x2C2728 swaps the kind first for kind 2), 0x231 /
    /// 0x232 when lifted (+0x36), its yaw to the wall, [64FBA8 + v] 2. shortcut: the stage objects first (0x3066E8:
    /// stages 1, 13, 15, 19, 34, 41, 42) are not ported, and [64FC30 + 4v] (0 here) is not held.
    fn wall_hit(&mut self, v: usize, q: usize, r: [u8; 16], g: &Ground) {
        const WALLED: [u16; 6] = [0x223, 0x224, 0x22D, 0x22E, 0x273, 0x274];
        let walls = |k: u32| matches!(k, 0xA..=0xD | 0x10 | 0x11 | 0x14 | 0x15 | 0x18);
        let s = self.s(v);
        let mut reach = f32::from_le_bytes([r[4], r[5], r[6], r[7]]);
        if self.f.fca2 != 0 && 2.5 < reach {
            reach = 2.5;
        }
        let mut way = self.s(q).b18.wrapping_add(0x4000);
        if r[0xC] == 2 && s.b4b == 3 {
            way = way.wrapping_add(0x8000);
        }
        let back = f32::from_bits(0x3E99_999A);
        let (x, z) = (s.pos[0] - sin16(way as i32) * back, s.pos[2] - cos16(way as i32) * back);
        let reach = reach + back;
        let mut w = g.ray((reach, 0xAAA, 0x11C7), x, z, way, 1);
        if walls(w.kind) {
            self.me(v).fc40 = 0;
        } else {
            w = g.ray((reach, 0xAAA, 0x31C7), x, z, way, 1);
            if walls(w.kind) {
                self.me(v).fc40 = if w.off & 0xFFFF > 0x7FFF { 2 } else { 1 };
            }
        }
        if !walls(w.kind) {
            return;
        }
        let m = self.me(v);
        m.x750 = [x + sin16(w.angle as i32) * w.dist, 0.0, z + cos16(w.angle as i32) * w.dist];
        (m.fc18, m.fc20, m.fc28, m.fc30, m.fc38, m.fc10) = (w.angle.wrapping_sub(w.off) & 0xFFFF, w.dist, w.kind as u8, 0, -1, 1);
        let to = w.angle.wrapping_sub(0x4000);
        let mut kind = r[0xC];
        if kind == 2 {
            if self.s(v).b4b == 3 {
                let b45 = &mut self.me(v).hit.b45;
                *b45 = match *b45 {
                    k @ (0 | 3 | 5 | 8 | 0xA) => k + 1,
                    k @ (1 | 4 | 6 | 9 | 0xB) => k - 1,
                    k => k,
                };
            } else {
                kind = 0;
            }
        }
        let behind = matches!(self.s(v).hit.b45, 1 | 4 | 6 | 9 | 0xB);
        let a = if kind != 2 && self.s(v).b36 == 1 {
            if behind {
                0x232
            } else {
                0x231
            }
        } else {
            WALLED.get(2 * usize::from(kind) + usize::from(behind)).copied().unwrap_or(NONE)
        };
        let a = self.sided(a, v);
        self.set_up(a, v);
        self.me(v).hit.b14 = if behind { to } else { to.wrapping_add(0x8000) };
        self.me(v).fba8 = 2;
    }

    /// 0x2CC0B8 (in 0x2CB3B8): a hit that takes `v`'s last health: a guard or a hit turned into the attack's knock-out
    /// reaction (0x2C2450), states 9 on an action below 0xE6 into 0x2C1918's, a hit into its K.O. remap (0x2C4478 on
    /// the action, 0x5A less for 0x8C..0xE5); the kind remapped by 0x2C2688.
    fn knocked_out(&mut self, v: usize) {
        if self.s(v).hit.state != 8 {
            let a = self.reaction_of(v);
            let a = self.sided(a, v);
            self.set_up(a, v);
        }
        let h = self.s(v).hit;
        if h.state == 9 && h.action < 0xE6 {
            let a = self.blown(v, 0);
            let a = self.sided(a, v);
            self.set_up(a, v);
        } else if h.state == 8 {
            let a = if (0x8C..0xE6).contains(&h.action) { h.action - 0x5A } else { h.action };
            let a = match KO_REMAP.iter().find(|r| r.0 == a || r.0 + 1 == a) {
                Some(r) => self.sided(r.1, v),
                None => a,
            };
            self.set_up(a, v);
        }
        let k = self.s(v).hit.b45;
        self.me(v).hit.b45 = match k {
            0 | 2 | 3 => 3,
            1 | 4 => 4,
            5 | 7 | 8 => 8,
            6 | 9 => 9,
            k => k,
        };
    }

    /// 0x2CC33C (in 0x2CB3B8): a combo past its limit ([64FB40] under [64FB30]) or the same attack again: `v`'s
    /// reaction by 0x2C1918 (`wall`, unless 0x2C08C0), else the attack's reaction of the kind 0x2C26D8 maps to
    /// (0x2C2A28; sided when its record has a byte 0xC), else the action 0xB4 / 0x5A on (0x2CECA8 / 0x2CECB8).
    fn combo_reaction(&mut self, v: usize, wall: bool) {
        let h = self.s(v).hit;
        let a = if wall && !self.knocks(v, h.action) {
            let a = self.blown(v, 4);
            self.sided(a, v)
        } else {
            let k = match h.b45 {
                0 | 2 | 3 => 0,
                1 | 4 => 1,
                5 | 7 | 8 => 5,
                6 | 9 => 6,
                k => k,
            };
            let a = self.react(v ^ 1, k);
            if self.record16(if a < 0x25D { v } else { v ^ 1 }, a)[0xC] != 0xFF {
                self.sided(a, v)
            } else if (0x32..0x8C).contains(&h.action) {
                h.action + 0xB4
            } else if (0x8C..0xE6).contains(&h.action) {
                h.action + 0x5A
            } else {
                a
            }
        };
        self.set_up(a, v);
    }

    /// 0x2CD198: `v` takes the reaction set up (0x5AE670): its action, next, state, +0x4B, +0x32, +0x3C, +0x3A, the
    /// yaws +0x14 / +0x18 / +0x1C, +0x46, +0x45, +0x3B 0; a hit not of the kinds 0xA / 0xB with +0x46 or test 0xB
    /// starts a combo watch ([64FAF0] 1, [64FB20], [64FAF8] by it); in the modes 9 / 0xB / 0xD / 0xF [64FB00] 1 on the
    /// kinds 0xA / 0xB; the attacker's [64FB70] 1.
    fn taken(&mut self, v: usize) {
        let h = self.s(v).hit;
        let s = self.me(v);
        (s.action, s.next, s.state, s.b4b, s.b32, s.b3c, s.b3a) = (h.action, h.next, h.state, h.b4b, h.b32, h.b3c, h.b3a);
        (s.b14, s.b18, s.b1c, s.b46, s.b45, s.b3b) = (h.b14, h.b14, h.b14, h.b46, h.b45, 0);
        let ab = (10..=11).contains(&h.b45);
        if !ab && (h.b46 != 0 || self.test(v, 0xB)) {
            let s = self.me(v);
            if s.fb28 == 0 {
                s.fb20 = s.fb18;
            }
            s.faf0 = 1;
            s.faf8 = match s.fb20 {
                1 => 0.75,
                2 => 0.625,
                _ => 0.5,
            };
        }
        if matches!(self.f.mode, 9 | 0xB | 0xD | 0xF) && self.s(v).fb00 == 0 && ab {
            self.me(v).fb00 = 1;
        }
        self.me(v ^ 1).fb70 = 1;
    }

    /// 0x2A0A90: in state 0 the walks 0x15..0x1C move `p` by its character's table (0x532D70; the far speeds while
    /// [64F4F8]: set beyond 2.5 apart, cleared within 2.0) along the way to the foe [64E460] turned by the record's
    /// (mirrored unless [64E440] 1; player 1's a half turn on).
    /// shortcut: [64E360] 1 (0x2A0B08, 0x2A0E14) and the steps 3..5 / 0x10 / 0x11 (0x2A0E60..) are not ported; the
    /// traces never reach them.
    pub(in crate::dead_or_alive::doa2) fn walk(&mut self, p: usize) {
        let s = self.s(p);
        if s.state != 0 || !(0x15..0x2D).contains(&s.action) {
            return;
        }
        let e45c = self.f.e45c;
        let m = self.me(p);
        if m.f4f8 != 0 {
            if e45c < 2.0 {
                m.f4f8 = 0;
            }
        } else if e45c > 2.5 {
            m.f4f8 = 1;
        }
        let far = usize::from(m.f4f8);
        // actions 0x15..0x1C: the record's pair and its sign
        let (k, neg) = match s.action {
            0x15 => (0, false),
            0x16 => (4, false),
            0x17 => (2, false),
            0x18 => (2, true),
            0x19 => (1, true),
            0x1A => (1, false),
            0x1B => (3, true),
            0x1C => (3, false),
            _ => return,
        };
        let walks = self.c.hits.walks.get(usize::from(s.chr)).map_or(&[][..], |w| &w[..]);
        let Some(&(way, speed)) = walks.get(5 * far + k) else { return };
        let way = if neg { way.wrapping_neg() } else { way };
        let way = if s.sc.e440 != 1 { way.wrapping_neg() } else { way };
        let way = (way as u32).wrapping_add(u32::from(self.f.e460)).wrapping_add(if p == 1 { 0x8000 } else { 0 }) & 0xFFFF;
        if speed != 0.0 {
            let m = self.me(p);
            m.pos[0] += speed * cos16(way as i32);
            m.pos[2] -= speed * sin16(way as i32);
        }
    }

    /// 0x29D740: a victim who took a hit (+0x3C, states 7..9 without +0x46 / +0x4B / [64FB90]) starts a slide back:
    /// the attacker's attack level (byte 0x1A: & 3 the height, >> 2 the side, swapped unless [64FAB0]) and hold
    /// (0x2C20F0) and its action's byte 7 pick the record (0x532640 + 0x70 a + 0x10 b, from byte 8 0x532B10 + 0x10 b);
    /// way: the attacker's yaw [64FAB8] a quarter on, turned by the record for a side; speed: twice the record's as
    /// close as the fighters are within its reach (half in state 8 / a down in 9), 0.3 of it the first frame. Then
    /// each slides on, slowing by the record's.
    pub(in crate::dead_or_alive::doa2) fn slides(&mut self) {
        let k = |a: u32| self.c.hits.slides.get((a.wrapping_sub(self.c.hits.slides_at) / 16) as usize).copied().unwrap_or_default();
        let sliding = |s: &doa2::commands::Side| matches!(s.state, 7..=9) && s.b46 == 0 && s.b4b == 0 && s.fb90 == 0;
        for p in 0..2 {
            let s = self.s(p);
            if s.b3c != 1 || !sliding(&s) {
                continue;
            }
            let q = p ^ 1;
            let a = self.s(q);
            let at = self.bin(q).attacks.get(usize::from(a.fae0)).cloned().unwrap_or_default();
            let hold = u16::from(matches!(at.hold as u16, 1 | 3 | 5 | 0xFFEB..=0xFFF4));
            let h = u32::from(at.level & 3).saturating_sub(1);
            let side = match at.level >> 2 {
                v if a.fab0 == 1 => v,
                1 => 2,
                2 => 1,
                _ => 0,
            };
            let row = 2 * h + u32::from(hold) + if side != 0 { 6 } else { 0 };
            let b = self.bin(q).actions.get(usize::from(a.faa8)).map_or(0, |r| r[6] as u8);
            let m = self.me(p);
            if b == 0 {
                (m.f4e0, m.f4e8) = (0.0, 0);
                continue;
            }
            let b = u32::from(b) - 1;
            let b = if side == 0 && (4..=6).contains(&b) { b - 4 } else { b };
            m.f4f0 = if b < 7 { 0x532640 + 0x70 * row + 16 * b } else { 0x532B10 + 16 * b };
            let r = k(m.f4f0);
            let way = u32::from(a.fab8) + 0x4000;
            let way = match side {
                1 => way.wrapping_sub(r.3 as u32),
                2 => way.wrapping_add(r.3 as u32),
                _ => way,
            };
            let [p0, p1] = [self.s(0).pos, self.s(1).pos];
            let (dx, dz) = (p1[0] - p0[0], p1[2] - p0[2]);
            let d = (dx * dx + dz * dz).sqrt();
            let mut v = if d < r.2 { r.0 * 2.0 * (r.2 - d) / r.2 } else { 0.0 };
            let m = self.me(p);
            (m.f4d8, m.f4e8) = (way, 1);
            if m.state == 8 || m.state == 9 && m.action >= 0xE6 {
                v *= 0.5;
            }
            m.f4e0 = v;
        }
        for p in 0..2 {
            let s = self.s(p);
            if !sliding(&s) {
                continue;
            }
            let r = k(s.f4f0);
            let m = self.me(p);
            let (sn, cs) = (sin16(m.f4d8 as i32), cos16(m.f4d8 as i32));
            if m.f4e8 != 0 {
                // [64F4FC] 0.3
                m.f4e8 -= 1;
                m.pos[0] += m.f4e0 * sn * f32::from_bits(0x3E99_999A);
                m.pos[2] += m.f4e0 * cs * f32::from_bits(0x3E99_999A);
            } else if 0.0 < m.f4e0 {
                m.pos[0] += m.f4e0 * sn;
                m.pos[2] += m.f4e0 * cs;
                let v = m.f4e0 - r.1;
                m.f4e0 = if v < 0.0 { 0.0 } else { v };
            }
        }
    }

    /// 0x29DC38: per player in state 9 on a falling hit (0x2C3748): launched (0x29E860) at +0x46 1, held 3 frames at
    /// the start ([64F4A0]; not at +0x64 4 nor relaunched in the air, 0x29DE88), then flying (0x29EDC0); [652E28] counts the frames in the air. The jumps (states 1 / 2 on
    /// 0x30..0x38 / 0x96..0x99) start at +0x42 1 ([64F468] 1; 0x29EF50) and fly at +0x42 1 / 2 (0x29F058). [64F468]
    /// cleared else.
    /// One tumbling off a danger zone's edge (+0x4C 1) starts it once (0x29F818, [64F468] 3; then 0x29FA00 with
    /// [64FBCA] 3) and tumbles (0x29FEB0) until it is down (+0x4C 2: [64F468] 0).
    /// shortcut: state 0xE (0x29DEF8..) is not ported.
    pub(in crate::dead_or_alive::doa2) fn airborne(&mut self, g: &Ground) {
        for p in 0..2 {
            let s = self.s(p);
            let k = if s.state == 9 { self.record16_now(p)[0xC] } else { 0xFF };
            if k == 0xFF {
                self.me(p).x2e28 = 0;
            }
            if s.b4c != 0 {
                if s.b4c == 1 {
                    if s.f468 != 3 {
                        self.tumble_off(p);
                        self.me(p).f468 = 3;
                        if self.f.fbca == 3 {
                            self.tumble_aim(p, g);
                        }
                    }
                    self.tumbling(p, g);
                    if self.s(p).b4c == 2 {
                        self.me(p).f468 = 0;
                    }
                }
                continue;
            }
            if s.state == 1 && (s.action == 0x35 || self.f.e312 == 1 && s.action == 0x33) {
                self.jumping(p, g, true);
                continue;
            }
            if s.state == 1 || s.state == 2 {
                if (0x30..0x39).contains(&s.action) || (0x96..0x9A).contains(&s.action) {
                    self.jumping(p, g, false);
                }
                continue;
            }
            if s.state == 0xE {
                continue;
            }
            if k == 0xFF {
                self.me(p).f468 = 0;
                continue;
            }
            if s.b46 == 1 {
                self.launch(p, k, g);
                // (held only when launched from the ground: not at +0x64 4 nor already in the air)
                let m = self.me(p);
                (m.f4a0, m.x2e28) = (if m.b64 != 4 && m.x2e28 == 0 { 3 } else { 0 }, 0);
            }
            if self.s(p).f4a0 != 0 {
                self.me(p).f4a0 -= 1;
            } else {
                self.fly(p, g);
            }
            let m = self.me(p);
            (m.x2e28, m.f468) = (m.x2e28.wrapping_add(1), 0);
        }
    }

    /// 0x29DDF8..0x29DE50: a jump's start (+0x42 1, once: 0x29EF50) and flight (+0x42 1 / 2: 0x29F058); `down`
    /// (0x29DD58..: state 1's 0x35, or 0x33 onto the lower floor) the jump down's (0x2A0480, 0x29FEB0).
    fn jumping(&mut self, p: usize, g: &Ground, down: bool) {
        let s = self.s(p);
        match s.b42 {
            0 => self.me(p).f468 = 0,
            1 if s.f468 != 1 => {
                if down {
                    self.jump_down(p, g);
                } else {
                    self.jump(p);
                }
                self.me(p).f468 = 1;
            }
            1 => {}
            _ if s.f468 != 1 => self.me(p).f468 = 0,
            _ => {}
        }
        if (1..=2).contains(&s.b42) {
            if down {
                self.tumbling(p, g);
            } else {
                self.jump_fly(p, g);
            }
            if self.s(p).b42 == 3 {
                self.me(p).f468 = 0;
            }
        }
    }

    /// 0x2A0480: the jump down onto the foe's landing spot (0x531C00; 0x35 its own): its fall 0.006 [64B4D4], up at 10x
    /// that (0x35: none), the frames until down there (rounded up, 0x3719D0); 0x33 lands short of it: 2.5 back from
    /// it when there is room (no wall that way within 0.5, 0x306E88, and over 2.5 + 0.1 y + 0.2 away), else on stage
    /// 19 by the wall there (0x306050 mode 1: [532DD8] along the wall's way turned by its distance, 0.5 back), else 1.5
    /// past it; its x / z speed to get there, the spot (at the ground's height) its own. shortcut: [532DD8] (not
    /// written in the traces) is taken as 2.0.
    fn jump_down(&mut self, p: usize, g: &Ground) {
        let fall = f32::from_bits(0x3BC4_9BA6);
        let s = self.s(p);
        let own = s.state == 1 && s.action == 0x35;
        let vy = fall * if own { 0.0 } else { 10.0 };
        let spot = if own { s.x1c00 } else { self.s(p ^ 1).x1c00 };
        let y = s.pos[1] - spot[1];
        let t = if fall == 0.0 { -(y / vy) } else { ((vy + (vy * vy + (fall + fall) * y).sqrt()) / fall).ceil() };
        let (dx, dz) = (spot[0] - s.pos[0], spot[2] - s.pos[2]);
        let dist = (dx * dx + dz * dz).sqrt();
        let way = i32::from(atan2(dx, dz));
        let mut to = [spot[0], spot[2]];
        if !own {
            let back = [spot[0] - sin16(way) * 2.5, spot[2] - cos16(way) * 2.5];
            let short = dist - 2.5 < y * f32::from_bits(0x3DCC_CCCD) + f32::from_bits(0x3E4C_CCCD) || {
                let (k, d) = g.first_hit(back[0], back[1], (way + 0x8000) as u32, 0);
                k < 8 || d < 0.5
            };
            to = if !short {
                back
            } else if self.f.e2e0 == 0x13 && g.nearest(spot[0], spot[2], 1).kind >= 8 {
                let w = g.nearest(spot[0], spot[2], 1);
                let a = w.angle as i32;
                let mut turn = ((w.dist * 16384.0 * 0.25) as i32).min(0x8000);
                turn = if 0x7FFF < (way - a) & 0xFFFF { turn + a } else { a - turn };
                let v = (turn - way) & 0xFFFF;
                if (v as u32).wrapping_sub(0x2AAB) < 0x2AAA {
                    turn = turn + 0x5555 - v;
                } else if (v as u32).wrapping_add(0xFFFF_5554) < 0x2AAA {
                    turn = turn + 0xAAAB - v;
                }
                let x = spot[0] + sin16(turn) * 2.0;
                let z = spot[2] + cos16(turn) * 2.0;
                [x - sin16(way) * 0.5, z - cos16(way) * 0.5]
            } else {
                [spot[0] + sin16(way) * 1.5, spot[2] + cos16(way) * 1.5]
            };
        }
        let m = self.me(p);
        let (vx, vz) = if 0.0 < t { ((to[0] - m.pos[0]) / t, (to[1] - m.pos[2]) / t) } else { (0.0, 0.0) };
        (m.vel, m.f4b0) = ([vx, vy, vz], fall);
        m.x1c00 = [to[0], g.height(to[0], to[1]), to[1]];
    }

    /// 0x29F818: a tumble's start: its speed what its place moved the frame before (0x531B80: now - before; y less
    /// 0.006 [64B4C4], at most 0), its fall 0.006; in a wall throw (0x2B8EA0 kind 5) straight down at 0.3 ([64B4CC]),
    /// no fall. shortcut: stage 3's lower floor (with [64E313] 1: 3.0 from the foe) is not ported.
    pub(super) fn tumble_off(&mut self, p: usize) {
        let k = f32::from_bits(0x3BC4_9BA6);
        let m = self.me(p);
        let [now, was] = m.place;
        let vy = now[1] - was[1] - k;
        (m.vel, m.f4b0) = ([now[0] - was[0], if 0.0 < vy { 0.0 } else { vy }, now[2] - was[2]], k);
        if self.wall_throw(p, 5) {
            let m = self.me(p);
            (m.vel[1], m.vel[0], m.f4b0) = (f32::from_bits(0xBE99_999A), 0.0, 0.0);
        }
    }

    /// 0x2A0988: the frames until a tumbling `p` (+0x4C 1, [64F468] 3) is down at its floor (0x2A02F0): falling
    /// [64F4B0] the root of y + v t - f t^2 / 2 rounded up (0x3719D0), else at its speed; 0 when not ahead.
    fn tumble_frames(&self, p: usize, g: &Ground) -> i32 {
        let s = self.s(p);
        if s.b4c != 1 || s.f468 != 3 {
            return 0;
        }
        let (y, vy, fall) = (s.pos[1] - self.floor(p, g), s.vel[1], s.f4b0);
        let t = if fall == 0.0 { -(y / vy) } else { ((vy + (vy * vy + (fall + fall) * y).sqrt()) / fall).ceil() } as i32;
        if -1 < t {
            t
        } else {
            0
        }
    }

    /// 0x29FA00: where a tumbling `p` comes down (0x531C00, at the ground's height): its place after the frames left
    /// (0x2A0988) at its x / z speed, unless that is over a wall (0x2BD2B8): flying at it, a third of the speed;
    /// still within 1.0 of it, kept 1.0 off; with the fall's spot ([64FBEA]: 0x5AE740) the speed and step turned
    /// towards it, both sides tumbling moved by the step's change ([64FCB0] 1). State 1's 0x33 lands at the place.
    /// shortcut: 0x2BD2B8 on stages 3 (lower floor), 0x10, 0x1A, 0x1E, 0x21 and 0x23 (their own circles / box) is
    /// not ported: it is 0x307D18 there too.
    pub(super) fn tumble_aim(&mut self, p: usize, g: &Ground) {
        let t = self.tumble_frames(p, g) as f32;
        let s = self.s(p);
        let mut d = if 0.0 < t { [s.vel[0] * t, s.vel[2] * t] } else { [0.0, 0.0] };
        let mut at = [s.pos[0] + d[0], s.pos[2] + d[1]];
        if !(s.state == 1 && s.action == 0x33) {
            let mut w = g.nearest(at[0], at[1], 3);
            if 8 <= w.kind && w.dist <= 0.0 && 0.0 < t && 0x7FFF < (i32::from(atan2(d[0], d[1])) - w.angle as i32 + 0x4000) & 0xFFFF {
                let m = self.me(p);
                d = [d[0] / 3.0, d[1] / 3.0];
                (m.vel[0], m.vel[2]) = (m.vel[0] / 3.0, m.vel[2] / 3.0);
                at = [m.pos[0] + d[0], m.pos[2] + d[1]];
                w = g.nearest(at[0], at[1], 3);
            }
            if 8 <= w.kind && w.dist - 1.0 <= 0.0 {
                let a = w.angle as i32;
                at[0] -= sin16(a) * (w.dist - 1.0);
                at[1] -= cos16(a) * (w.dist - 1.0);
                if self.f.fbea != -1 {
                    let x = self.f.x740;
                    let a = i32::from(atan2(at[0] - x[0], at[1] - x[2])) - i32::from(atan2(d[0], d[1]));
                    let (sn, cs) = (sin16(a), cos16(a));
                    let m = self.me(p);
                    let (vx, vz) = (m.vel[0], m.vel[2]);
                    (m.vel[2], m.vel[0]) = (-vx * sn + vz * cs, vx * cs + vz * sn);
                    d = [d[0] * cs + d[1] * sn, -d[0] * sn + d[1] * cs];
                }
                let s = self.s(p);
                let off = [at[0] - d[0] - s.pos[0], at[1] - d[1] - s.pos[2]];
                for q in [p ^ 1, p] {
                    let m = self.me(q);
                    if q == p || m.b4c == 1 {
                        (m.pos[0], m.pos[2], m.sc.fcb0) = (m.pos[0] + off[0], m.pos[2] + off[1], 1);
                        if q != p {
                            (m.x1c00[0], m.x1c00[2]) = (m.x1c00[0] + off[0], m.x1c00[2] + off[1]);
                        }
                    }
                }
            }
        }
        self.me(p).x1c00 = [at[0], g.height(at[0], at[1]), at[1]];
    }

    /// 0x29FEB0: a tumble's frame: the speed added (state 1 at +0x42 1 going down: +0x42 2); once the fall is done
    /// ([64FBCA] 2 or more) and not kept ([64FBD8]) landing (0x2A03D0) at its floor going down; the fall taken off.
    fn tumbling(&mut self, p: usize, g: &Ground) {
        let m = self.me(p);
        for i in 0..3 {
            m.pos[i] += m.vel[i];
        }
        if m.state == 1 && m.b42 == 1 && m.vel[1] < 0.0 {
            m.b42 = 2;
        }
        if (self.f.fbca as u8) >= 2 && self.s(p).fbd8 == 0 && self.s(p).pos[1] <= self.floor(p, g) && self.s(p).vel[1] < 0.0 {
            self.land(p, g);
        }
        let m = self.me(p);
        m.vel[1] -= m.f4b0;
    }

    /// 0x29EF50: a jump's start by its record (0x5324C0 by +0x43 / +0x44: frames, way): up half the fall of its frames
    /// (less 0.0001), the way over the frames along the yaw +0x14.
    fn jump(&mut self, p: usize) {
        let s = self.s(p);
        let j = &self.c.hits;
        let (n, way) = j.jumps.get(3 * usize::from(s.b43) + usize::from(s.b44)).copied().unwrap_or_default();
        let n = n as f32;
        let up = n * j.jump_fall[0] * 0.5 - j.jump_lift;
        let v = if way == 0.0 { 0.0 } else { way / n };
        let yaw = (s.b14 & 0xFFFF) as i32;
        self.me(p).vel = [cos16(yaw) * v, up, -(sin16(yaw) * v)];
    }

    /// 0x29F058: a jump's frame: the speed added; while pushed (+0x3F 1) in state 1 the x / z speed halves instead
    /// (not in action 0x38 or against a foe in 0x38 / state 0xC / 0xF), in state 2 it carries the foe along (not
    /// against a foe in state 0xC / 0xF); landing (0x2A03D0) at the floor going down; the fall taken off, x / z
    /// slowed; +0x42 2 past the top.
    fn jump_fly(&mut self, p: usize, g: &Ground) {
        let (s, foe) = (self.s(p), self.s(p ^ 1));
        self.me(p).pos[1] += s.vel[1];
        let foe_free = foe.state != 0xC && foe.state != 0xF;
        if s.b3f == 1 && s.state == 1 && s.action != 0x38 && !(foe.state == 1 && foe.action == 0x38) && foe_free {
            let m = self.me(p);
            (m.vel[0], m.vel[2]) = (m.vel[0] * 0.5, m.vel[2] * 0.5);
        } else {
            let m = self.me(p);
            m.pos[0] += s.vel[0];
            m.pos[2] += s.vel[2];
            if s.b3f == 1 && s.state == 2 && foe_free {
                let o = self.me(p ^ 1);
                o.pos[0] += s.vel[0];
                o.pos[2] += s.vel[2];
            }
        }
        if self.s(p).pos[1] <= self.floor(p, g) && self.s(p).vel[1] < 0.0 {
            self.land(p, g);
        }
        let fall = self.c.hits.jump_fall;
        let m = self.me(p);
        m.vel[1] -= fall[0];
        m.vel[0] *= fall[1];
        m.vel[2] *= fall[2];
        if m.b42 == 1 && m.vel[1] < 0.0 {
            m.b42 = 2;
        }
    }

    /// 0x29E860: `p` launched by falling record `k`: lifted to its character's lowest height over the floor, the fall
    /// and slowing of its kind, the speed and pitch of the record turned by the attack's byte 0x21 and +0x45 (x the
    /// character's speed), along its yaw +0x14 a half turn on (0x29E510); +0x46 2 going up, else 3. Over a danger
    /// zone's edge ([64FBB0] 1) where it will land (0x531C00): the frames until it falls to the height at (0, 0)
    /// (0x305668), rounded up (0x3719D0), along its x / z speed, at the ground's height there.
    fn launch(&mut self, p: usize, k: u8, g: &Ground) {
        let s = self.s(p);
        let h = &self.c.hits;
        let chr = usize::from(s.chr);
        // the height from the place before (0x531B80): +0x64 4 as it is, 5 at most 0.2 ([64B4B0]) over the floor; the
        // reactions 0xA / 0xB and the actions 0x1A4..0x1A7 as they are; else at least the fighter's height over the
        // floor (but the actions 0x15C..0x15F, 0x188, 0x189)
        let was = s.place[0][1];
        self.me(p).pos[1] = match s.b64 {
            4 => was,
            5 => was.min(self.floor(p, g) + f32::from_bits(0x3E4C_CCCD)),
            _ if (0xA..=0xB).contains(&s.b45) || (0x1A4..0x1A8).contains(&s.action) => was,
            _ => {
                let lowest = h.heights.get(chr).copied().unwrap_or(0.0) * h.height_scale + self.floor(p, g);
                if was < lowest && !matches!(s.action, 0x15C..=0x15F | 0x188 | 0x189) {
                    lowest
                } else {
                    was
                }
            }
        };
        let (mut pitch, mut speed, kind) = h.falls.get(usize::from(k)).copied().unwrap_or_default();
        let kind = h.fall_kinds.get(usize::from(kind)).copied().unwrap_or_default();
        let q = p ^ 1;
        // +0x64 2 / 4: the turns 0x5324B8, else by the foe's attack (+0x21)
        let at = if matches!(s.b64, 2 | 4) { 2 } else { self.bin(q).attacks.get(usize::from(self.s(q).fae0)).map_or(0, |a| a.r1e[3]) };
        let (dp, sp) = h.turns.get(usize::from(at)).and_then(|t| t.get(usize::from(s.b45))).copied().unwrap_or_default();
        speed = speed * sp * h.speeds.get(chr).copied().unwrap_or(0.0);
        pitch = pitch.wrapping_add(dp);
        if s.fb00 != 0 && pitch & 0xFFFF <= 0x4000 {
            // in a juggle a low launch flattens: x 0.9 ([64B4B8]) ^ ([64FB00] - 1). shortcut: 0x3719F0 (libm's pow in
            // soft doubles) as a product of doubles, as in `scale`
            let k = (1..s.fb00).fold(1.0, |p, _| p * f64::from(0.9f32)) as f32;
            pitch = ((pitch & 0xFFFF) as f32 * k) as i32;
        }
        // the reactions 1 / 4 / 6 / 9 / 0xB fly the way the victim faces, the others away
        let yaw = (if matches!(s.b45, 1 | 4 | 6 | 9 | 0xB) { s.b14 } else { s.b14.wrapping_sub(0x8000) } & 0xFFFF) as i32;
        let up = cos16(pitch) * speed;
        let m = self.me(p);
        (m.f4b0, m.f4b8, m.f4c0) = (kind[0], kind[1], kind[2]);
        (m.f4c8, m.f4d0) = (cos16(yaw) * kind[3], sin16(yaw) * kind[3]);
        m.vel = [cos16(yaw) * up, sin16(pitch) * speed, -(sin16(yaw) * up)];
        m.flown = [0.0; 3];
        if 0.0 <= m.vel[1] {
            m.b46 = 2;
        } else {
            // 0x29EC4C: launched going down: past the top at once, its fall
            (m.b46, m.f4b0) = (3, m.f4b8);
        }
        if m.fbb0 == 1 {
            let (y, vy, fall) = (m.pos[1] - g.height(0.0, 0.0), m.vel[1], m.f4b0);
            let t = if fall == 0.0 { -(y / vy) } else { ((vy + (vy * vy + (fall + fall) * y).sqrt()) / fall).ceil() };
            let (x, z) = if 0.0 < t { (m.pos[0] + m.vel[0] * t, m.pos[2] + m.vel[2] * t) } else { (m.pos[0], m.pos[2]) };
            m.x1c00 = [x, g.height(x, z), z];
        }
    }

    /// 0x29EDC0: one frame in the air: the speed added to the place and the way flown, landing (0x2A03D0) at the floor;
    /// the x / z speed slowed, the fall added (past the top +0x46 3 and its fall).
    fn fly(&mut self, p: usize, g: &Ground) {
        let m = self.me(p);
        for i in 0..3 {
            m.flown[i] += m.vel[i];
            m.pos[i] += m.vel[i];
        }
        if self.s(p).pos[1] <= self.floor(p, g) {
            self.land(p, g);
        }
        let m = self.me(p);
        m.vel[0] = m.vel[0] * m.f4c0 - m.f4c8;
        m.vel[2] = m.vel[2] * m.f4c0 - m.f4d0;
        m.vel[1] -= m.f4b0;
        if m.b46 == 2 && m.vel[1] < 0.0 {
            (m.b46, m.f4b0) = (3, m.f4b8);
        }
    }

    /// 0x2A03D0: landed: +0x46 4 in state 9 (+0x42 3 in states 1, 2 and 0xE), on the floor (0x2A02F0) but falling
    /// off a danger zone's edge ([64FBB0] 1, +0x4C 0); +0x4C 1 becomes 2.
    fn land(&mut self, p: usize, g: &Ground) {
        match self.s(p).state {
            9 => self.me(p).b46 = 4,
            1 | 2 | 0xE => self.me(p).b42 = 3,
            _ => {}
        }
        let s = self.s(p);
        if s.fbb0 == 1 && s.b4c == 0 {
            return;
        }
        if s.b4c == 1 {
            self.me(p).b4c = 2;
        }
        self.me(p).pos[1] = self.floor(p, g);
    }

    /// 0x2C02D8: the damage of attacker `q`'s attack [64FAE0] (its record's byte 0x23) and of the combo's [64FC50].
    fn attack_damage(&self, q: usize) -> u32 {
        let s = self.s(q);
        let at = |i: u8| u32::from(self.bin(q).attacks.get(usize::from(i)).map_or(0, |a| a.damage));
        at(s.fae0) + if s.fc50 != 0xFF { at(s.fc50) } else { 0 }
    }

    /// 0x2CDBD0: the damage scale of `v`'s reaction (+ 0.0001): states 0xA / 0xB by [64FB10] (1: 1.5, 2: 1.25); states
    /// 8 / 9 by the kind, how `v` was caught ([64FB18], [64FB20]), [652EA8] ([64FCC0] 1) and [652EB0] ([64FAF8]);
    /// x 0.7^([64FB00] - 1) in a juggle; [64FCC0] cleared first. Only with [64FBA0] 0 or 2. The state and kind are the
    /// reaction's (0x5AE670) on a hit, `v`'s own (`own`) when the damage is taken (0x2CD958).
    pub(in crate::dead_or_alive::doa2) fn scale(&mut self, v: usize, own: bool) -> f32 {
        let s = self.s(v);
        self.me(v).fcc0 = 0;
        let mut f = 1.0f32;
        if s.fba0 == 0 || s.fba0 == 2 {
            let (state, b45) = if own { (s.state, s.b45) } else { (s.hit.state, s.hit.b45) };
            if state == 0xA || state == 0xB {
                f = match s.sc.fb10 {
                    1 => 1.5,
                    2 => 1.25,
                    _ => 1.0,
                };
            } else if state == 8 || state == 9 {
                let mut k = b45;
                let mut kinds = (10..=11).contains(&k);
                if kinds && (s.was.b4b == 0 || s.was.b4b == 2) {
                    k = if s.was.b34 == 1 { 5 } else { 0 };
                    kinds = false;
                }
                f = if kinds {
                    match s.x2eb0 {
                        2 => s.faf8,
                        1 if s.fb18 == 1 || s.fb18 == 2 => 1.5,
                        _ => 1.25,
                    }
                } else if s.fb18 == 3 {
                    if s.fb20 == 1 {
                        f32::from_bits(0x3F19_999A)
                    } else {
                        0.5
                    }
                } else if s.x2ea8 == 1 {
                    self.me(v).fcc0 = 1;
                    if s.fb18 != 0 {
                        1.6
                    } else {
                        1.5
                    }
                } else {
                    match (s.fb18, k) {
                        (1, _) => 1.5,
                        (2 | 4, _) | (_, 1 | 5..=7) => 1.25,
                        (_, 2) => 0.8,
                        _ => 1.0,
                    }
                }
            }
        }
        if s.fb00 != 0 {
            // shortcut: 0x3719F0 (libm's pow in soft doubles) as a product of doubles; equal for a few hits
            f *= (1..s.fb00).fold(1.0, |p, _| p * f64::from(0.7f32)) as f32;
        }
        f + f32::from_bits(0x38D1_B717)
    }

    /// 0x2CCB20: the foe's attack hit `v` this frame (its +0x3E): unless `v` cannot be hit now (0x2CC898), the hit's
    /// record on the attacker ([64FAE0] attack, [64FAA8] action, [64FAB0] its [64E440], [64FAB8] yaw, [64FC50]
    /// 0x2C4720), `v`'s [64FB18] (0x2C2A90), and the reaction: its kind (the reaction index +0x45: hit / guard,
    /// standing / crouching, from behind), its action (the attack record's, 0x2C47E8; low ones lifted off the ground,
    /// sided by 0x2CE5F0) set up by 0x2CE480; whether one was (+0x3C).
    fn struck(&mut self, v: usize, g: &Ground) -> bool {
        let q = v ^ 1;
        self.me(q).fae8 = 0;
        self.me(q).fc50 = 0xFF;
        self.me(v).hit.b3c = 0;
        if self.s(q).b3e != 1 || !self.hittable(v) {
            return false;
        }
        let at = self.attack(q);
        let back = self.hit_from_behind(v);
        let a = self.s(q);
        let m = self.me(q);
        (m.fae0, m.faa8, m.fab0, m.fab8) = (at, a.action, a.sc.e440 as u8, a.b18 as u16);
        let k = self.combo_attack(q);
        self.me(q).fc50 = k;
        let fb18 = self.caught(v);
        self.me(v).fb18 = fb18;
        self.me(v).x2eb0 = 0;
        let s = self.s(v);
        let r = if s.fc60 == 1 || s.b4b == 1 {
            self.me(v).hit.b45 = if back { 0xB } else { 0xA };
            let mut r = self.reaction(v);
            if (0xA..=0xB).contains(&s.state) {
                let k = if self.test(v, 7) {
                    match s.sc.fb10 {
                        1 => 0.75,
                        2 => 0.625,
                        _ => 0.5,
                    }
                } else {
                    0.5
                };
                let m = self.me(v);
                (m.x2eb0, m.faf0, m.faf8) = (2, 1, k);
            } else {
                let m = self.me(v);
                match fb18 {
                    1 => (m.faf8, m.faf0, m.x2eb0) = (0.75, 1, 1),
                    2 => (m.faf8, m.faf0, m.x2eb0) = (0.625, 1, 1),
                    _ if s.state == 1 => (m.faf8, m.x2eb0, m.faf0) = (0.5, 3, 1),
                    _ if m.faf0 == 1 => m.x2eb0 = 2,
                    _ => (m.faf8, m.faf0, m.x2eb0) = (0.5, 1, 0),
                }
            }
            self.me(v).fc98 = 1;
            // [64B5D0] / [64B5D4]: low over the floor, the lifting reactions become their grounded ones
            let low = |a: &Self, h: f32| a.s(v).sk.joints[0][1] <= a.floor(v, g) + h;
            if (0x15A..0x15C).contains(&r) && low(self, 0.4) {
                r = match (back, s.b35 != 0) {
                    (true, true) => 0x15F,
                    (true, false) => 0x15D,
                    (false, true) => 0x15E,
                    (false, false) => 0x15C,
                };
                self.me(v).fc98 = 0;
            } else if (0x180..0x182).contains(&r) && low(self, 0.8) {
                r = if back { 0x183 } else { 0x182 };
                self.me(v).fc98 = 0;
            }
            r
        } else {
            let k = if back && !self.test(v, 5) {
                Some(match (s.b34 != 0, fb18 != 0) {
                    (false, true) => 4,
                    (false, false) => 1,
                    (true, true) => 9,
                    (true, false) => 6,
                })
            } else if s.b34 == 0 {
                let neutral = self.neutral_guard(v);
                if (s.b41 == 1 && !neutral) || s.state == 7 {
                    Some(2)
                } else if s.b41 == 2 && !neutral {
                    Some(if a.b4e < 2 { 0 } else { 7 })
                } else {
                    Some(if fb18 != 0 { 3 } else { 0 })
                }
            } else if s.b41 == 1 && !self.neutral_guard(v) {
                (a.b4e >= 2).then_some(2)
            } else if (s.b41 == 2 && !self.neutral_guard(v)) || s.state == 7 {
                Some(7)
            } else {
                Some(if fb18 != 0 { 8 } else { 5 })
            };
            match k {
                Some(k) => {
                    self.me(v).hit.b45 = k;
                    self.reaction(v)
                }
                None => NONE,
            }
        };
        if r != NONE {
            let r = self.sided(r, v);
            self.set_up(r, v);
        }
        self.s(v).hit.b3c == 1
    }

    /// 0x2CC898: whether `v` can be hit now (not down, not held, not rising, not behind the attacker (0x2C48B0), ...;
    /// some cases clear `v`'s [64E438]).
    fn hittable(&mut self, v: usize) -> bool {
        let q = v ^ 1;
        let (s, a) = (self.s(v), self.s(q));
        let st = s.state;
        if (0xA..=0xB).contains(&st) && s.b4b == 1 || st == 0xC || st == 0xF || s.fb60 == 1 || (s.fb90 == 1 && s.fbb0 == 1) {
            return false;
        }
        if st == 0xD && (0x40..0x68).contains(&s.action) || st == 0x10 && s.fb78 == 1 && s.b39 == 0 {
            return false;
        }
        let clear = |a: &mut Self| {
            a.me(v).sc.e438 = 0;
            false
        };
        if st == 3 && s.fb78 == 1 && s.b39 == 0 {
            return clear(self);
        }
        if (1..=2).contains(&st) && s.b42 == 1 && a.b4e == 3 {
            return false;
        }
        if st == 0xD && (0xB1..0xBB).contains(&s.action) || self.behind(q) || self.f.fc80 == 1 {
            return false;
        }
        if s.chr == 7 && st == 0xD && s.action == 0xF5 && a.b4e == 2 {
            return clear(self);
        }
        if a.chr == 0x11 && a.state == 3 && ((0xE8..0xF2).contains(&a.action) || (0x111..0x11B).contains(&a.action)) && st == 9 {
            return clear(self);
        }
        a.b5d != 1 || a.b5e < 0x1E
    }

    /// 0x2C48B0: the foe is behind `p` (the way from `p`'s place 0x531B80 to the foe's more than a quarter turn off
    /// `p`'s yaw 0x2BE8D8).
    fn behind(&self, p: usize) -> bool {
        let (a, b) = (self.s(p).place[0], self.s(p ^ 1).place[0]);
        let way = u32::from(atan2(b[0] - a[0], b[2] - a[2]));
        (self.yaw(p).wrapping_add(0x4000).wrapping_sub(way).wrapping_add(0x4000) & 0xFFFF) > 0x8000
    }

    /// 0x2C0578: `v` hit from behind (0x2BED70 kind 0 in neutral without [64FC60], else kind 1).
    fn hit_from_behind(&mut self, v: usize) -> bool {
        let s = self.s(v);
        let yaw = s.b1c.wrapping_sub(self.s(v ^ 1).b18).wrapping_add(0x8000);
        self.bedc0(v, yaw, u8::from(!(s.state == 0 && s.fc60 == 0)))
    }

    /// 0x2C4868: `v` in neutral on action 4 or 0x11.
    fn neutral_guard(&self, v: usize) -> bool {
        let s = self.s(v);
        s.state == 0 && (s.action == 4 || s.action == 0x11)
    }

    /// 0x2C4720: with test 9 the attack index of the action after the attacker's (its bin's record + 1), when that
    /// attack's byte 0x1A (the level) & 3 is 2 (mid) or the foe is standing in neutral (0x2C46E8); else 0xFF.
    fn combo_attack(&self, q: usize) -> u8 {
        if !self.test(q, 9) {
            return 0xFF;
        }
        let s = self.s(q);
        let bin = self.own_or_thrower(q);
        let k = self.record(bin, s.action.wrapping_add(1))[3] as u8;
        let level = self.bin(q).attacks.get(usize::from(k)).map_or(0, |r| r.level);
        let foe = self.s(q ^ 1);
        if level & 3 == 2 || (foe.b4b == 0 && foe.b34 == 0) {
            k
        } else {
            0xFF
        }
    }

    /// 0x2C2A90: how `v` was caught ([64FB18]): 1 throwing / rising / guarding in neutral, 2 early in a move, 3 hit,
    /// 4 from behind, 1 on actions 0x39..0x3F of state 1; shortcut: modes [64E2E2] 7 / 0xB with [651318] are not ported.
    fn caught(&mut self, v: usize) -> u8 {
        let s = self.s(v);
        let st = s.state;
        if st == 0x10 || (s.b4b == 3 && s.fc60 == 0) {
            return 1;
        }
        if (2..=3).contains(&st) && s.b39 < 2 {
            return 2;
        }
        if st == 8 || s.fb58 == 1 {
            return 3;
        }
        if st == 0xD && self.attack(v) == 2 || s.fc08 == 1 {
            return 2;
        }
        if st == 0xD && (0xC3..=0xC5).contains(&s.action) || self.neutral_guard(v) {
            return 1;
        }
        if self.hit_from_behind(v) {
            return 4;
        }
        u8::from(st == 1 && (0x39..=0x3F).contains(&s.action))
    }

    /// 0x2C47E8: the reaction action of `v`'s kind (+0x45) in the attacker's attack record.
    fn reaction(&self, v: usize) -> u16 {
        self.react(v ^ 1, self.s(v).hit.b45)
    }

    /// 0x2C2A28: the reaction of kind `k` in attacker `q`'s attack record (its u16 `k`).
    fn react(&self, q: usize, k: u8) -> u16 {
        let Some(r) = self.bin(q).attacks.get(usize::from(self.attack(q))) else { return 0 };
        match k {
            0..=9 => r.react[usize::from(k)] as u16,
            10 => r.r14,
            11 => r.r16,
            _ => 0,
        }
    }

    /// 0x2C2450: the reaction of `v`'s kind group in the attacker's attack record (kinds 0 / 2 / 3: its u16 3, 1 / 4:
    /// 4, 5 / 7 / 8: 8, 6 / 9: 9); from the kind 10 on the one set up.
    fn reaction_of(&self, v: usize) -> u16 {
        let h = self.s(v).hit;
        match h.b45 {
            0 | 2 | 3 => self.react(v ^ 1, 3),
            1 | 4 => self.react(v ^ 1, 4),
            5 | 7 | 8 => self.react(v ^ 1, 8),
            6 | 9 => self.react(v ^ 1, 9),
            _ => h.action,
        }
    }

    /// 0x2BDAA0: the state of action `a` for `p` (from 0x25D in the foe's bin).
    fn state16(&self, a: u16, p: usize) -> u8 {
        self.record16(if a < 0x25D { p } else { p ^ 1 }, a)[3]
    }

    /// 0x2C08C0: action `a` of `p` knocks down (its record's byte 2: 6 / 7, or the move end 0x5B1A18 1).
    fn knocks(&self, p: usize, a: u16) -> bool {
        let r = self.record16(if a < 0x25D { p } else { p ^ 1 }, a)[2];
        (6..=7).contains(&r) || self.c.fight.move_ends.get(usize::from(r)).is_some_and(|e| e.0 == 1)
    }

    /// 0x2C1918: the reaction `v` is blown into by table `mode` (0 0x5A8608, 1 0x5A8668, 4 0x5A86C8; other modes
    /// 0x158, 0x159 from behind) by the attacker's +0x58 (0..5) and +0x38; the one set up for the kinds 0xA / 0xB or
    /// +0x58 from 6.
    fn blown(&self, v: usize, mode: u8) -> u16 {
        let (h, a) = (self.s(v).hit, self.s(v ^ 1));
        let behind = matches!(h.b45, 1 | 4 | 6 | 9 | 0xB);
        if (10..=11).contains(&h.b45) || a.b58 >= 6 {
            return h.action;
        }
        let t = match mode {
            0 => &BLOWN[0],
            1 => &BLOWN[1],
            4 => &BLOWN[2],
            _ => return if behind { 0x159 } else { 0x158 },
        };
        t[12 * usize::from(behind) + 2 * usize::from(a.b58) + usize::from(a.b38 != 0)]
    }

    /// 0x2C4938: the blow record (0x5AADA8 by character) of attacker `q`'s action in states 2 / 3.
    fn blow(&self, q: usize) -> Option<[u8; 16]> {
        let s = self.s(q);
        if !(2..=3).contains(&s.state) {
            return None;
        }
        self.c.hits.blows.get(usize::from(s.chr))?.iter().find(|r| u16::from_le_bytes([r[0], r[1]]) == s.action).copied()
    }

    /// 0x2B97F8: `v`'s reaction is a hit (state 8; state 9 when its group's reaction 0x2C2450 is one).
    fn is_hit(&self, v: usize) -> bool {
        match self.s(v).hit.state {
            8 => true,
            9 => self.state16(self.reaction_of(v), v) == 8,
            _ => false,
        }
    }

    /// 0x2B9858: `v`'s reaction against a wall of kind 0xE: a hit's own, else its group's (0x2C2450) sided when that
    /// is a hit; 0xFFFF none.
    fn danger_reaction(&mut self, v: usize) -> u16 {
        let h = self.s(v).hit;
        if h.state == 8 {
            return h.action;
        }
        let a = self.reaction_of(v);
        if self.state16(a, v) == 8 {
            self.sided(a, v)
        } else {
            NONE
        }
    }

    /// 0x2CE5F0: the reaction `a` sided for `v`: the pending +0x3A (`v`'s, flipped with [652E78]); actions from 0x150
    /// with a record's +8 take the attacker's +0x38 into it, lower ones become their mirror (+ 1) by it.
    fn sided(&mut self, a: u16, v: usize) -> u16 {
        let q = v ^ 1;
        let s = self.s(v);
        let b3a = if s.x2e78 == 1 { s.b3a ^ 1 } else { s.b3a };
        self.me(v).hit.b3a = b3a;
        let b38 = self.s(q).b38;
        if a >= 0x150 {
            let bin = if a < 0x25D { v } else { q };
            if self.record16(bin, a)[8..12] == [0; 4] || b38 == 0 {
                return a;
            }
        } else if b38 == 0 {
            return a;
        }
        let m = b38 == if self.s(q).sc.e440 == 1 { 1 } else { 2 };
        if a >= 0x150 {
            self.me(v).hit.b3a = i8::from(!m);
            return a;
        }
        let side = if matches!(s.hit.b45, 1 | 4 | 6 | 9) { m == (b3a == 0) } else { m == (b3a == 1) };
        a + u16::from(side)
    }

    /// 0x2CE480: `v`'s reaction set up as `a`: +0x32 (from 0x25D the attacker's), its state (0x2BDAA0), +0x3C 1, its yaw
    /// (0x2CDFD0; from behind for the kinds 1 / 4 / 6 / 9 / 0xB), +0x4B 3 and +0x46 1 when its record's byte 0xC is not
    /// 0xFF (0x2C0548).
    fn set_up(&mut self, a: u16, v: usize) {
        let b32 = u8::from(a >= 0x25D);
        let bin = if a < 0x25D { v } else { v ^ 1 };
        let r = self.record16(bin, a);
        let h = &mut self.me(v).hit;
        (h.b32, h.next, h.action, h.state, h.b3c) = (b32, NONE, a, r[3], 1);
        let behind = matches!(h.b45, 1 | 4 | 6 | 9 | 0xB);
        let yaw = self.reaction_yaw(v, behind);
        let h = &mut self.me(v).hit;
        h.b14 = yaw;
        (h.b4b, h.b46) = if r[0xC] != 0xFF { (3, 1) } else { (0, 0) };
    }

    /// 0x2CDFD0: the yaw of `v`'s reaction: the attacker's +0x18 (or the camera's way [64E460] when its attack's byte
    /// 0x22 is set) turned by the reaction record's +8 (mirrored by the attacker's +0x3A), half a turn more unless
    /// `behind` (player 0 by the camera's way: the other way round).
    fn reaction_yaw(&self, v: usize, behind: bool) -> u32 {
        let q = v ^ 1;
        let h = self.s(v).hit;
        let r = self.record16(if h.b32 == 1 { q } else { v }, h.action);
        let mut turn = u32::from_le_bytes([r[8], r[9], r[10], r[11]]);
        let a = self.s(q);
        if a.b3a == 1 {
            turn = turn.wrapping_neg();
        }
        let cam = self.bin(q).attacks.get(usize::from(self.attack(q))).is_some_and(|r| r.r1e[4] != 0);
        let (base, half) = if !cam {
            (a.b18, !behind)
        } else if v != 0 {
            (u32::from(self.f.e460), !behind)
        } else {
            (u32::from(self.f.e460), behind)
        };
        base.wrapping_add(turn).wrapping_sub(if half { 0x8000 } else { 0 }) & 0xFFFF
    }

    /// 0x2A0328: the floor under `p`: [64F490] on a raised part (+0x4C, [64FBB0] by [64E312], [64FBD8]), else the
    /// ground's height at its place (0x305668).
    pub(super) fn floor(&self, p: usize, g: &Ground) -> f32 {
        let s = self.s(p);
        let raised = s.b4c == 0 && ((self.f.e312 == 0 && s.fbb0 == 1) || (self.f.e312 == 1 && s.fbb0 != 2));
        if raised || s.fbd8 == 1 {
            s.f490
        } else {
            g.height(s.pos[0], s.pos[2])
        }
    }
}

/// 0x2C16B8: state 0xD on actions 0xB1..0xBA (Kasumi's 0x18B / 0x18C): rising.
fn rising(state: u8, action: u16, chr: u8) -> bool {
    state == 0xD && ((0xB1..0xBB).contains(&action) || (chr == 5 && (0x18B..0x18D).contains(&action)))
}

/// 0x2C1918's tables 0x5A8608 / 0x5A8668 / 0x5A86C8: [from behind][the attacker's +0x58 (0..5)][its +0x38 set].
const BLOWN: [[u16; 24]; 3] = [
    [0x88, 0x88, 0x88, 0x88, 0x46, 0x52, 0x46, 0x52, 0x88, 0x58, 0x146, 0x144, 0x8A, 0x8A, 0x8A, 0x8A, 0x48, 0x44, 0x48, 0x44, 0x8A, 0x58, 0x148, 0x144],
    [0x5C, 0x4A, 0x5C, 0x4A, 0x46, 0x52, 0x46, 0x52, 0x7C, 0x58, 0x146, 0x144, 0x5E, 0x4C, 0x5E, 0x4C, 0x48, 0x44, 0x48, 0x44, 0x185, 0x58, 0x148, 0x144],
    [0x161, 0x161, 0x161, 0x161, 0x160, 0x160, 0x160, 0x160, 0x160, 0x160, 0x160, 0x160, 0x163, 0x163, 0x163, 0x163, 0x162, 0x162, 0x162, 0x162, 0x162, 0x162, 0x162, 0x162],
];

/// 0x2C4478's table 0x5ABF40: (action, its K.O. reaction); the action after each takes the same.
const KO_REMAP: [(u16, u16); 5] = [(0x60, 0x114), (0x5C, 0x88), (0x5E, 0x8A), (0x66, 0x3E), (0x72, 0x144)];

/// 0x2C20F0: a hold code that misses ([64FAB0]-free slides read it too): 0xFFEB..0xFFF4 and kinds 1 / 3 / 5.
fn miss_kind(c: u16) -> bool {
    matches!(c, 1 | 3 | 5 | 0xFFEB..=0xFFF4)
}
