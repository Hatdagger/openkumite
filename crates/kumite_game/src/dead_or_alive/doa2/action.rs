//! The action state machines (SLUS_200.71 0x2C8BB0, the fight frame's after the hits): per player by its state +0x33
//! the handler that takes the next action +0x30 the input step picked, or ends the move (0x2CE1C8: the action it
//! ends in), and sets an action (0x2BF750: the action, its state, "a move starts"); then the move start 0x2CE0F8.
//! Read op by op from the executable (doa2core RE.md "The action state machines"); `bNN` / `fNNN` / `xNNNN` fields
//! are commands::Side's.

use super::chooser::{Common, Fighter};
use super::commands::{Fight, Hit, Side, Was, NONE};
use super::ground::Ground;
use super::vmath::{atan2, cos16, sin16};
use crate::dead_or_alive::doa2;

pub mod crossover;
mod hits;
mod push;
mod walls;
pub(super) use walls::slow_fall;

pub(super) struct Ac<'a> {
    pub(super) f: &'a mut Fight,
    pub(super) d: [&'a Fighter; 2],
    pub(super) c: &'a Common,
}

/// 0x2C8BB0: a frame of both players' state machines (fighter tables `d` by bin slot, = side in a 1v1).
pub fn frame(f: &mut Fight, d: [&Fighter; 2], c: &Common, g: &Ground) {
    let mut a = Ac { f, d, c };
    a.f.x2eb2 = 0;
    // shortcut: 0x2C4078 (tag-ins, [64FC00] 1 / 2) is not ported; it does nothing in a 1v1; port with tag
    for s in a.f.sides.iter_mut().filter(|s| s.fc00 != 0) {
        s.next = NONE;
    }
    for p in 0..2 {
        let s = a.f.sides[p];
        if (10..=11).contains(&s.state) && s.fc10 != 0 {
            a.frames_of(s.action, p ^ 1);
            a.wall_turn(p);
        }
    }
    for p in 0..2 {
        a.f.sides[p].fbf0 = 0;
        let s = a.f.sides[p];
        // shortcut: +0x30 0xC3 runs 0x2C2FC8 (tag); port with tag
        if s.next == 0xC3 {
            continue;
        }
        if s.fbb0 != 0 {
            a.zone_frame(p, g);
            continue;
        }
        match s.state {
            0 => a.neutral(p),
            1 | 2 => a.stepping(p),
            3 => a.moving(p),
            8 | 9 => a.hit(p),
            12 => a.down(p),
            4 | 6 | 10 | 11 => a.throws(p, g),
            7 => a.guard(p),
            14 => a.ground_attack(p, g),
            _ => a.other(p),
        }
        if a.f.x2eb2 == 1 {
            break;
        }
    }
    for p in 0..2 {
        a.combo_watch(p);
    }
    // shortcut: [64EF5C] runs 0x2C6B50 per side (not in VERSUS); port with the modes that set it
}

impl Ac<'_> {
    fn me(&mut self, p: usize) -> &mut Side {
        &mut self.f.sides[p]
    }
    fn s(&self, p: usize) -> Side {
        self.f.sides[p]
    }
    /// The fighter tables of bin slot `slot` (= its side in a 1v1).
    fn bin(&self, slot: usize) -> &Fighter {
        self.d[slot & 1]
    }
    /// The bin of player `p`'s action records: the foe's when `p` is thrown (+0x32 == 1).
    fn own_or_thrower(&self, p: usize) -> usize {
        if self.s(p).b32 == 1 {
            p ^ 1
        } else {
            p
        }
    }
    fn record(&self, bin: usize, a: u16) -> [u16; 7] {
        self.bin(bin).actions.get(usize::from(a)).copied().unwrap_or_default()
    }
    /// 0x2BDA40: the state of action `a` for player `p` (byte 3 of its record).
    fn state_of(&self, a: u16, p: usize) -> u8 {
        self.record(self.own_or_thrower(p), a)[2] as u8
    }
    /// 0x2BD998: the state of `p`'s action.
    fn state_now(&self, p: usize) -> u8 {
        self.state_of(self.s(p).action, p)
    }
    /// 0x2BD8F0: the attack record index of `p`'s action (byte 4).
    fn attack(&self, p: usize) -> u8 {
        self.record(self.own_or_thrower(p), self.s(p).action)[3] as u8
    }
    /// 0x2C0490 / 0x2C3688: the 16-byte record of action `a` (the executable's for 0x1E..0x25C, else bin `bin`'s [8]).
    fn record16(&self, bin: usize, a: u16) -> [u8; 16] {
        if (0x1E..0x25D).contains(&a) {
            return self.c.fight.actions.get(usize::from(a - 0x1E)).copied().unwrap_or_default();
        }
        let i = if a >= 0x25D { a - 0x23F } else { a };
        self.bin(bin).actions_b.get(usize::from(i)).copied().unwrap_or_default()
    }
    /// 0x2BD9F8 / 0x2BD950: the 16-byte record of `p`'s action (the thrower's when thrown).
    fn record16_now(&self, p: usize) -> [u8; 16] {
        self.record16(self.own_or_thrower(p), self.s(p).action)
    }
    /// 0x2C07F8: the frame data of action `a` in `p`'s bin into [64E510..].
    pub(super) fn frames_of(&mut self, a: u16, p: usize) {
        self.f.e51 = self.bin(p).frames.get(usize::from(a)).copied().unwrap_or_default();
    }

    /// 0x2BDED8: test `kind` of player `p` against the executable's lists (0x2BE1C8: character, state, action).
    pub(super) fn test(&self, p: usize, kind: usize) -> bool {
        let (me, foe) = (self.s(p), self.s(p ^ 1));
        let listed = |k: usize, chr: &Side, of: &Side| self.c.fight.state_tests.get(k).is_some_and(|l| l.iter().any(|&(c, st, a)| (c == 0xFF || c == chr.chr) && st == of.state && a == of.action));
        match kind {
            0 => listed(0, &foe, &foe) || self.foe_rising(p),
            1 => listed(1, &me, &foe),
            2 => listed(2, &me, &me) || me.state == 7 || (me.state == 0 && (0x15..0x2D).contains(&me.action)),
            3 => listed(3, &me, &me) || me.x2ea0 == 1,
            5 => {
                listed(5, &me, &me)
                    || (me.state == 3 && (0x8A..0x90).contains(&me.action))
                    || (me.state == 0xD && me.action.wrapping_sub(0x12) < 2)
                    || (me.state == 5 && me.action.wrapping_sub(0x74) < 2)
            }
            7 | 11 | 14 | 15 | 16 | 18 => listed(kind, &foe, &me),
            4 | 6 | 8 | 9 | 10 | 12 | 17 | 20 | 21 | 22 => listed(kind, &me, &me),
            _ => false,
        }
    }
    /// 0x2C1658: the foe is in state 0xD on action 0xB1..0xBA (or Kasumi's 0x18B / 0x18C).
    pub(super) fn foe_rising(&self, p: usize) -> bool {
        let foe = self.s(p ^ 1);
        foe.state == 0xD && (foe.action.wrapping_sub(0xB1) < 10 || (foe.chr == 5 && foe.action.wrapping_sub(0x18B) < 2))
    }
    /// 0x2C05E0 (0x2BEDC0 kind 1): `p` turned away from the camera's way ([652E70 + p]; [652E78 + p] = 0).
    fn turned(&mut self, p: usize) -> bool {
        let yaw = self.s(p).b1c.wrapping_sub(if p == 0 { 0 } else { 0x8000 }).wrapping_sub(u32::from(self.f.e460));
        let t = (yaw.wrapping_add(0x4000) & 0xFFFF) > 0x8000;
        let m = self.me(p);
        (m.x2e78, m.x2e70) = (0, u8::from(t));
        t
    }
    /// 0x2BEC68: which side of the foe `p` faces from (1: turned away from the way to the foe, [64E460]), by 0x2BEDC0
    /// kind 1 when Ryu faces back (0x2030E8) or in guard / hit states 7..0xB / 0xF (0x2C25F0), else kind 0 (the
    /// character's limits 0x5A8540 and its turn by +0x34 (0x52F0C8), mirrored by +0x3A); kept in [652E80] / [652E88]
    /// and the foe's hit record +0x29.
    pub(super) fn side_of(&mut self, p: usize) -> bool {
        self.f.between();
        let s = self.s(p);
        let yaw = s.b1c.wrapping_sub(u32::from(self.f.e460)).wrapping_add(if p == 0 { 0 } else { 0x8000 });
        let t1 = self.bedc0(p, yaw, u8::from(self.faces_back(p) || (7..=0xB).contains(&s.state) || s.state == 0xF));
        let m = self.me(p);
        (m.x2e80, m.x2e88) = (m.x2e70, m.x2e78);
        self.me(p ^ 1).h29 = u8::from(t1);
        t1
    }
    /// 0x2BEDC0: whether `p` at `yaw` from the foe is turned away ([652E70]): kind 2 / 3 past an eighth of a turn,
    /// kind 0 by the character's limits 0x5A8540 and its turn by +0x34 (0x52F0C8), mirrored by +0x3A ([652E78] the
    /// second test), other kinds past a quarter turn.
    pub(super) fn bedc0(&mut self, p: usize, yaw: u32, kind: u8) -> bool {
        let s = self.s(p);
        let (t1, t6) = if kind == 2 || kind == 3 {
            ((yaw.wrapping_add(0x2000) & 0xFFFF) > 0x4000, false)
        } else if kind != 0 {
            ((yaw.wrapping_add(0x4000) & 0xFFFF) > 0x8000, false)
        } else {
            let chr = usize::from(s.chr);
            let turn = self.c.end_turns.get(chr).map_or(0, |t| t[usize::from(s.b34 == 1)]) as i16 as i32;
            let t0 = (if s.b3a == 1 { yaw.wrapping_neg() } else { yaw } & 0xFFFF) as i32;
            let a1 = (0x4000 - turn) & 0xFFFF;
            let [lo, hi] = self.c.facing_limits.get(chr).copied().unwrap_or_default();
            if lo >= t0 {
                (false, a1 < t0)
            } else if t0 < 0x10000 - hi {
                (true, a1 + 0x8000 < t0)
            } else {
                (false, false)
            }
        };
        let m = self.me(p);
        (m.x2e70, m.x2e78) = (u8::from(t1), u8::from(t6));
        t1
    }
    /// 0x2030E8: Ryu (4) on one of his actions that face back (0x3B5340) unless +0x36 is 1.
    pub(super) fn faces_back(&self, p: usize) -> bool {
        let s = self.s(p);
        s.chr == 4 && self.c.facing_backs.contains(&s.action) && s.b36 != 1
    }
    /// 0x2C0B50: `p` in state 2 / 3 / 0xE on an action of its character's list 0x5A81D0 with the fighters closer than
    /// its distance (the first when `near`, else the second).
    fn close(&mut self, p: usize, near: bool) -> bool {
        let s = self.s(p);
        if !((2..=3).contains(&s.state) || s.state == 0xE) {
            return false;
        }
        let c = self.c;
        let mut hit = false;
        for &(a, d1, d0) in c.fight.near.get(usize::from(s.chr)).into_iter().flatten().take(21) {
            if s.action == a {
                self.turned(p ^ 1);
                if self.f.e45c <= if near { d1 } else { d0 } {
                    hit = true;
                }
            }
        }
        hit
    }

    /// 0x2BF750: player `p` takes action `a` (+0x3B = `b3b`), its state from its record; "a move starts" (+0x3C).
    fn set_action(&mut self, a: u16, p: usize, b3b: u8) {
        let s = self.s(p);
        if s.was.b3b != 1 && s.fb68 < 3 && self.test(p, 5) {
            self.me(p).b14 = if s.was.state == 1 && s.was.action == 0x32 { s.was.b1c & 0xFFFF } else { s.was.b14.wrapping_sub(0x8000) & 0xFFFF };
        }
        let m = self.me(p);
        (m.b3b, m.action, m.next, m.b32) = (b3b, a, NONE, 0);
        let st = self.state_now(p);
        let m = self.me(p);
        (m.state, m.b3c) = (st, 1);
        if self.close(p, true) {
            self.me(p).fb08 = 1;
        }
    }

    /// 0x2C35F0: the move-end table's index of `p`'s action (byte 2 of its record: the 16-byte one in states 7..9 / 15).
    pub(super) fn end_index(&self, p: usize) -> u8 {
        let s = self.s(p);
        let slot = usize::from(if s.b32 == 1 { s.fbf8 } else { s.b61 });
        if (7..=9).contains(&s.state) || s.state == 15 {
            self.record16(slot, s.action)[2]
        } else {
            self.record(slot, s.action)[1] as u8
        }
    }
    /// 0x2BDAD0: the action `p`'s move ends in (0x5B1A18 by the record's index; neutral 0 / crouch 0xA turn to the
    /// guards 0xC6 / 0xC7 while F is held); returns the table's other half.
    fn after_move(&mut self, p: usize) -> u16 {
        let mut i = self.end_index(p);
        if self.s(p).fca0 == 1 {
            if let Some(&(_, to)) = self.c.fight.move_end_remap.iter().find(|r| r.0 == i) {
                i = to;
            }
        }
        // shortcut: entries past 251 are game state, not the table; none seen
        let (ret, a) = self.c.fight.move_ends.get(usize::from(i)).copied().unwrap_or_default();
        self.me(p).action = a;
        if i == 0x49 && self.down_held(p) {
            self.me(p).action = 0xA;
        }
        if self.s(p).action == 0 && self.f_held(p) && self.s(p).x2e80 == 0 {
            self.me(p).action = 0xC6;
        } else if self.s(p).action == 0xA && self.f_held(p) && self.s(p).x2e80 == 0 {
            self.me(p).action = 0xC7;
        }
        if i == 0xAA {
            let fa70 = self.f.fa70;
            let m = self.me(p);
            if m.fa80 >= fa70 && m.chr == 0x11 {
                m.action = 0x11B;
            }
            m.fa80 = m.fa80.wrapping_add(1);
        } else {
            self.me(p).fa80 = 0;
        }
        ret
    }
    /// 0x203910: a human's down was held within the last 15 frames ([64DB98] = 1).
    fn down_held(&mut self, p: usize) -> bool {
        let s = self.s(p);
        if s.health == 0 || s.next != NONE {
            return false;
        }
        if s.b0 == 0 || self.f.ef60 != 0 || self.f.db90 != 0 {
            // the CPU's: its record's +0xF3 (once), at level 6 up against a foe in state 0x10 its +0x4E not 3, else a
            // coin; never with [64EF60] / [64DB90]. shortcut: the demo's 0x372FC0 ([64E2E2] 7 / 0xB) is not ported
            let r = &mut self.f.cpu[p];
            if r.0[0xF3] as i8 != 0 {
                r.0[0xF3] = 0;
                return true;
            }
            let foe = self.s(p ^ 1);
            let yes = if self.f.e4d5 >= 6 && foe.state == 0x10 { foe.b4e != 3 } else { self.f.rand() & 1 != 0 };
            return yes && self.f.ef60 == 0 && self.f.db90 == 0;
        }
        let r = &s.ring;
        let (mut i, mut n) = (i32::from(r.newest), 0u32);
        loop {
            let e = r.at[(i & 15) as usize];
            if e.held & 0x10 != 0 {
                self.me(p).gb98 = 1;
                return true;
            }
            i -= 1;
            if i < 0 {
                i = 15;
            }
            n += u32::from(e.frames);
            if n >= 15 {
                return false;
            }
        }
    }
    /// 0x203AE0: a human holds F in the fight (newest ring entry).
    fn f_held(&self, p: usize) -> bool {
        let s = self.s(p);
        s.health != 0 && self.f.e4e1 == 1 && self.f.ef60 == 0 && self.f.db90 == 0 && s.b0 != 0 && s.ring.at[usize::from(s.ring.newest & 15)].held & 1 != 0
    }
    /// 0x2C12F0: where `p` faces against the camera's way: 0 / 1 / 2 / 3 by quarter (0 / 1 swapped when +0x35 == 1).
    fn facing_quarter(&self, p: usize) -> u8 {
        let s = self.s(p);
        let cam = if p == 0 { u32::from(self.f.e460).wrapping_sub(0x8000) & 0xFFFF } else { u32::from(self.f.e460) };
        let a = cam.wrapping_sub(s.b14) & 0xFFFF;
        let mut q = if a.wrapping_sub(0x238F) < 0x38E2 {
            2
        } else if a.wrapping_sub(0x5C71) < 0x471E {
            1
        } else if 0x38E1 < a.wrapping_add(0xFFFF_5C71) {
            0
        } else {
            3
        };
        if s.b35 == 1 && q < 2 {
            q ^= 1;
        }
        q
    }

    /// 0x2CE1C8: `p`'s move ends: the action it ends in (the attack's 0x1C when it hit, else 0x2BDAD0's), its state.
    fn move_end(&mut self, p: usize) {
        let m = self.me(p);
        (m.fbf0, m.b3b) = (1, 0);
        if m.fc10 == 1 && (0xA..=0xB).contains(&m.state) {
            self.me(p).fbd0 = self.thrown_damage(p) as u8;
        }
        let s = self.s(p);
        let mut to = NONE;
        if (2..=3).contains(&s.state) && s.fae8 == 1 {
            let atk = self.bin(p).attacks.get(usize::from(self.attack(p))).map_or(NONE, |r| r.r1c);
            to = atk;
            if s.chr == 2 && atk == 0xDF {
                if self.turned(p) {
                    to = 0x12;
                } else if self.s(p ^ 1).fbb8 == 1 && self.s(p ^ 1).health != 0 {
                    to = NONE;
                }
            }
        }
        if to != NONE {
            self.set_action(to, p, 0);
        } else {
            let r = self.after_move(p);
            self.me(p).b32 = 0;
            let st = if r == 0 { self.state_now(p) } else { self.record16_now(p)[3] };
            let m = self.me(p);
            (m.state, m.next, m.b3c, m.b3b) = (st, NONE, 1, 0);
        }
        if self.s(p).state == 0xC {
            let q = self.facing_quarter_after_b35(p);
            self.me(p).b37 = q;
        }
        if self.s(p).state == 9 {
            let who = if self.s(p).action < 0x25D { p } else { p ^ 1 };
            let r = self.record16(who, self.s(p).action)[0xC];
            self.me(p).b46 = u8::from(r != 0xFF);
            // a wall throw's fall faces the wall's place, turned back unless the record's side is 1 (0x2BF360);
            // [64FBA8] 4
            let s = self.s(p);
            if r != 0xFF && s.fc10 == 1 && !matches!(s.fba0, 2 | 4) {
                let at = u32::from(atan2(-(s.x750[2] - s.pos[2]), s.x750[0] - s.pos[0]));
                let at = if self.wall_side(p) == 1 { at } else { at.wrapping_add(0x8000) & 0xFFFF };
                let m = self.me(p);
                (m.b1c, m.b14, m.fba8) = (at, at, 4);
            }
        }
    }
    /// 0x2CDED8: a thrown `p`'s damage at its move's end: 0x2BFEB0 with [64FAD0] its [64F240] + 1, x the scale
    /// 0x2CDBD0; the foe's [64FCD8] / [64FCE0] count it unscaled, its hit record's +0x16 the scaled. shortcut: the hit
    /// record's +0x1C (the scale) is not kept, as in take_damage.
    fn thrown_damage(&mut self, p: usize) -> u16 {
        let was = self.s(p).fad0;
        self.me(p).fad0 = self.s(p).sc.f240.wrapping_add(1);
        let raw = f32::from(self.damage(p));
        let k = self.scale(p, true);
        self.me(p).fad0 = was;
        let dmg = (raw * k) as i32 as u16;
        let o = self.me(p ^ 1);
        (o.fcd8, o.h16, o.fce0) = (raw as i32 as u16, dmg, (f32::from(o.fce0) + raw) as i32 as u16);
        dmg
    }
    /// 0x2BF360: +0x45 1 when `p`'s wall throw record ([64FC48]) has the side byte 1, else 0; the side byte (0: none).
    pub(super) fn wall_side(&mut self, p: usize) -> u8 {
        let (h, at) = (&self.c.hits, self.s(p).fc48);
        let i = at.wrapping_sub(h.wall_throws_at) / 0x14;
        let side = if at == 0 { 0 } else { h.wall_throws.get(i as usize).map_or(0, |r| r.5) };
        self.me(p).b45 = u8::from(side == 1);
        side
    }
    /// +0x35 = (action == 0x69), then +0x37 = 0x2C12F0 (on entering the down state).
    fn facing_quarter_after_b35(&mut self, p: usize) -> u8 {
        let b35 = u8::from(self.s(p).action == 0x69);
        self.me(p).b35 = b35;
        self.facing_quarter(p)
    }

    /// 0x2C8D70 (state 0): take the next action, its stance details by its state; else return to stance.
    fn neutral(&mut self, p: usize) {
        let s = self.s(p);
        if s.b3b == 2 {
            if s.next != NONE {
                self.set_action(s.next, p, 3);
            }
            return;
        }
        if s.next == NONE {
            return self.neutral_idle(p);
        }
        let mode = self.state_of(s.next, p);
        let mut skip = false;
        if (1..=2).contains(&mode) {
            let m = self.me(p);
            m.b42 = 0;
            m.b43 = if m.chr == 0x11 { 1 } else { 2 };
            m.b44 = match m.next {
                0x38 | 0x94 | 0x95 => 2,
                0x30 | 0x90 | 0x91 => 0,
                _ => 1,
            };
        } else if mode == 0xE {
            self.me(p).b42 = 0;
            self.me(p).x2eb8 = 0;
            self.turn_to_camera(p);
        } else if mode == 0xD && s.chr == 9 && s.next == 0xE0 && self.s(p ^ 1).chr == 1 {
            self.me(p).next = 0xE1;
        }
        let s = self.s(p);
        if mode != 0 {
            if !(s.chr == 7 && (s.action == 0xE6 || s.action == 0xE8) && (s.next.wrapping_sub(0xEB) < 2 || s.next == 0xF1)) {
                self.set_action(s.next, p, 0);
            }
            return self.neutral_end(p);
        }
        if s.action == s.next && s.state == 0 && (s.b48 == 0 || !self.test(p, 4)) {
            skip = true;
        }
        if !skip && s.state == 0 && (s.action == 4 || s.action == 0x11) && s.b48 == 0 && (s.next == 4 || s.next == 0x11) {
            skip = true;
        }
        if skip {
            return self.neutral_end(p);
        }
        if s.state != 0 {
            self.me(p).action = if s.b34 == 0 { 0 } else { 0xA };
        }
        let mut go = self.may_change(p);
        let s = self.s(p);
        if s.chr == 0xD && s.action == 0xE2 && s.next == 0xE7 {
            go = false;
        }
        if s.chr == 7 {
            match s.action {
                0xE6 | 0xE8 if s.next.wrapping_sub(0xE9) < 2 => go = false,
                0xED if s.next == 0xF2 => go = false,
                0xEE if s.next == 0xE9 => go = false,
                0xEF if s.next == 0xEA => go = false,
                _ => {}
            }
        }
        if !go {
            return self.neutral_end(p);
        }
        // standing guard / crouch pairs: 0xA..0xC from 7..9 only, else 7..9; 1 / 2 out of a guard become 0xE / 0xF
        let guarded = |a: u16| a.wrapping_sub(7) < 10 || a == 0xC7 || a == 0xC9;
        let (a, n) = (s.action, s.next);
        match n {
            0xA..=0xC => {
                let from = n - 3;
                if a != from && a.wrapping_sub(0xA) >= 3 && !matches!(a, 0x10 | 0xC7 | 0xC9) {
                    self.me(p).next = from;
                }
            }
            1 if a != 0xE && guarded(a) => self.me(p).next = 0xE,
            2 if a != 0xF && guarded(a) => self.me(p).next = 0xF,
            _ => {}
        }
        let s = self.s(p);
        if s.b34 == 0 && s.next == 0xC7 {
            self.rush_speed(p);
        }
        let n = self.s(p).next;
        self.set_action(n, p, 0);
        if self.close(p, true) {
            self.me(p).fb08 = 1;
        }
        self.neutral_end(p)
    }
    /// 0x2C9000..0x2C91F8: whether the stance action may change to the next (the walk / step actions 3..0x11 keep
    /// going into their own continuations).
    fn may_change(&mut self, p: usize) -> bool {
        let s = self.s(p);
        let n = s.next;
        match s.action {
            3 => !(n == 1 || n == 0x14),
            4 | 15 => n != 2,
            5 => {
                if n == 1 || n == 0x14 {
                    let dist = self.f.e45c;
                    if (s.b3f == 1 && !self.turned(p)) || (5.0 <= dist && self.turned(p)) {
                        self.me(p).next = 6;
                        true
                    } else {
                        false
                    }
                } else {
                    true
                }
            }
            6 => !(n == 1 || n == 0x14 || n == 3),
            7..=9 => {
                if n == s.action + 3 {
                    self.rush_speed(p);
                    false
                } else {
                    true
                }
            }
            14 => !(n == 1 || n == 0x14),
            16 => !matches!(n, 0xB | 1 | 0x14 | 0xA),
            17 => !matches!(n, 0xC | 2 | 0xA),
            _ => true,
        }
    }
    /// +0x10 = 2.0 when the foe steps (state 2 / 3) with +0x4E below 2.
    fn rush_speed(&mut self, p: usize) {
        let foe = self.s(p ^ 1);
        if (2..=3).contains(&foe.state) && foe.b4e < 2 {
            self.me(p).f10 = 2.0;
        }
    }
    /// An action of state 0xE whose attack's bin [4] byte 1 is 1 turns to the camera's way.
    fn turn_to_camera(&mut self, p: usize) {
        let a = usize::from(self.attack(p));
        if self.bin(p).attack_turns.get(a) == Some(&1) {
            let cam = u32::from(self.f.e460);
            self.me(p).b14 = if p == 0 { cam } else { cam.wrapping_sub(0x8000) & 0xFFFF };
        }
    }
    /// 0x2CA978 (state 0xE: attacks on the ground and onto it): a queued action of state 0xE taken at +0x3B 2 (not on
    /// a foe in state 0xF); at the move's end (+0x3B 1, or +0x42 3) its attack's bin [4] follow-up: +0x18 onto a foe
    /// in state 0xF unless byte 8 is 1 ([64FCA0] 1), else +0x1A; none: the move ends (0x2CE1C8). Running with byte 8
    /// 1 onto a foe in state 0xF at +0x42 2: on reaching the floor (0.2 over it, [64B5C4]) +0x18 once ([652EB8]).
    /// First Tengu's (0x11) 0x14A at +0x48 1 ends (+0x42 3) by a wall within 2 a quarter turn from +0x18 (0x306E88), or
    /// turned away (0x2C05E0) with the fighters over 2 apart.
    fn ground_attack(&mut self, p: usize, g: &Ground) {
        let s = self.s(p);
        if s.chr == 0x11 && s.action == 0x14A && s.b48 == 1 {
            let (kind, d) = g.first_hit(s.pos[0], s.pos[2], s.b18.wrapping_add(0x4000), 0);
            if (kind >= 8 && d < 2.0) || (self.turned(p) && 2.0 < self.f.e45c) {
                self.me(p).b42 = 3;
            }
        }
        let s = self.s(p);
        let foe_down = self.s(p ^ 1).state == 0xF;
        if s.b3b == 2 && s.next != NONE && !foe_down {
            if self.state_of(s.next, p) == 0xE {
                self.me(p).action = s.next;
            }
            self.me(p).next = NONE;
        }
        let s = self.s(p);
        let r = self.bin(p).b4.get(usize::from(self.attack(p))).copied().unwrap_or([0; 32]);
        let (b8, onto, after) = (r[8], u16::from_le_bytes([r[0x18], r[0x19]]), u16::from_le_bytes([r[0x1A], r[0x1B]]));
        if s.b3b == 1 || s.b42 == 3 {
            self.me(p).b42 = 0;
            let a = if foe_down && b8 != 1 {
                self.me(p).fca0 = u8::from(onto != NONE);
                onto
            } else {
                self.me(p).fca0 = 0;
                after
            };
            if a == NONE {
                self.move_end(p);
            } else {
                self.set_action(a, p, 0);
            }
        } else if s.x2eb8 == 0 && b8 == 1 && onto != NONE && foe_down && s.b42 == 2 && s.pos[1] <= self.floor(p, g) + f32::from_bits(0x3E4C_CCCD) {
            self.me(p).x2eb8 = 1;
            self.me(p).pos[1] = self.floor(p, g);
            self.set_action(onto, p, 0);
        }
    }

    /// 0x2C948C: a move whose +0x3B is 1 ends; the next action is used up.
    fn neutral_end(&mut self, p: usize) {
        if self.s(p).b3b == 1 {
            self.move_end(p);
        }
        self.me(p).next = NONE;
    }
    /// 0x2C94AC: state 0 without a next action: back to the stance (0 / crouch 0xA), the walks end.
    fn neutral_idle(&mut self, p: usize) {
        let s = self.s(p);
        if s.state != 0 {
            self.me(p).action = if s.b34 == 0 { 0 } else { 0xA };
        }
        if s.b3b == 1 {
            return self.move_end(p);
        }
        let a = self.s(p).action;
        if a == 0 || a == 6 || self.test(p, 4) {
            return;
        }
        if s.chr == 0xD && a == 0xE7 {
            return self.set_action(0, p, 0);
        }
        if s.chr == 7 {
            if a == 0xF2 {
                return self.set_action(0, p, 0);
            }
            if a.wrapping_sub(0xE9) < 2 {
                return self.set_action(0xE4, p, 0);
            }
        }
        if a.wrapping_sub(0xD) < 3 {
            return;
        }
        if a == 0xC7 {
            // shortcut: 0x29B3E0 (then +0x10 = 2.0 by the foe's step) is not ported; port with the motions
            return;
        }
        if a >= 0x15 {
            return;
        }
        let n = if a == 5 {
            6
        } else if a.wrapping_sub(7) < 10 {
            0xD
        } else {
            0
        };
        self.me(p).next = n;
        self.set_action(n, p, 0);
    }

    /// 0x2C9700 (states 1 / 2: steps, dashes).
    fn stepping(&mut self, p: usize) {
        let s = self.s(p);
        if s.b3b == 1 {
            return self.move_end(p);
        }
        if s.state == 2 && s.b3b == 2 {
            if s.next != NONE {
                self.set_action(s.next, p, 3);
            }
            return;
        }
        if s.b42 == 3 {
            if s.action.wrapping_sub(0x30) < 9 {
                let m = self.me(p);
                if (m.chr == 4 && (m.next == 0xEE || m.next == 0x12A)) || (m.chr == 0x11 && m.next.wrapping_sub(0x104) < 3) {
                    m.next = NONE;
                }
                let s = self.s(p);
                if s.action == 0x35 || s.next == NONE {
                    return self.move_end(p);
                }
                return self.set_action(s.next, p, 0);
            }
            if s.action.wrapping_sub(0x96) < 4 {
                self.move_end(p);
            }
            return;
        }
        if s.state != 1 || s.next == NONE || s.action == 0x35 {
            return;
        }
        if s.b42 == 0 {
            if s.next.wrapping_sub(0x96) < 4 {
                return;
            }
            if s.action == 0x31 {
                match s.next {
                    0x30 => self.me(p).b44 = 0,
                    0x38 => self.me(p).b44 = 2,
                    _ => {}
                }
            }
            self.set_action(s.next, p, 0);
            if self.s(p).state == 0xE {
                self.me(p).x2eb8 = 0;
                self.turn_to_camera(p);
            }
            return;
        }
        if self.state_of(s.next, p) == 2 {
            if s.chr == 0x11 && s.next.wrapping_sub(0x104) < 3 {
                if s.b3b == 2 {
                    self.set_action(s.next, p, 3);
                }
                return;
            }
            // shortcut: Ryu's 0xEE / 0x12A run 0x2BBB18 (not ported); port with it
            if s.chr == 4 && (s.next == 0xEE || s.next == 0x12A) {
                return;
            }
            if u32::from(s.next).wrapping_sub(0x9A) < 6 {
                return;
            }
            return self.set_action(s.next, p, 0);
        }
        if s.next.wrapping_sub(0x15) < 0x1B || s.next.wrapping_sub(0x6C) < 6 {
            self.set_action(s.next, p, 0);
        }
        // shortcut: else 0x2BBB18 (not ported); port with it
    }

    /// 0x2C9AF0 (state 3: a move): +0x3B 1 ends it, 2 takes the next action at once.
    fn moving(&mut self, p: usize) {
        let s = self.s(p);
        if s.b3b == 1 {
            self.move_end(p);
        } else if s.b3b == 2 && s.next != NONE {
            self.set_action(s.next, p, 3);
        }
    }

    /// 0x2CAC50 (state 12: down): a next action is taken unless the foe is tagging in; else +0x35 / +0x37.
    fn down(&mut self, p: usize) {
        let s = self.s(p);
        if s.next != NONE && self.s(p ^ 1).fc00 == 0 {
            self.set_action(s.next, p, 0);
            self.me(p).fb78 = 1;
            return;
        }
        let q = self.facing_quarter_after_b35(p);
        self.me(p).b37 = q;
    }

    /// 0x2CACF8 (the other states).
    fn other(&mut self, p: usize) {
        let s = self.s(p);
        // shortcut: state 0xD actions 0xC4 / 0xC5 ending (+0x3B 1, or [64FAC8] >= 0x23 with +0x3C 0) run 0x2853E8 and
        // 0x2C31C0 (a side's reset); port with the round flow
        if s.b3b == 1 && !self.rising_again(p) {
            self.me(p).fb58 = 0;
            self.move_end(p);
        }
        let s = self.s(p);
        if s.next == NONE {
            return;
        }
        if s.b3b == 2 {
            self.set_action(s.next, p, 3);
        } else if s.state == 5 {
            self.set_action(s.next, p, 0);
        }
    }
    /// 0x2C6840 (the win's fight logic, after the hits): [64FD04] = [64FD05] once; with a winner [64E4E4] the loser
    /// standing (state 0, actions 0 / 0xC6) at 0 health goes down (0x2C1388), standing on a time over ([64E4F1] 2)
    /// takes 0xAC once ([64FCF0]); the winner standing turns to its pose's view (0x2C7648) and takes its pose
    /// [64FD00] once, the loser's +0x53 0. Then per player (the winner, or one with health; not with [64E312] 1): state
    /// 0xC takes its end by +0x35 / +0x37 (0x5AE498), state 9's 0x23B / 0x23C end their move, 0xC7 standing goes
    /// to 0xD, Tina's (7) 0xE4 to 0xEB, Ein's (0x11) 0x110 in state 0xD to 0x11B; a walk stops (0x2C6B50).
    /// shortcut: mode 9's 0x2C6BF8 (the pose) is not ported
    fn win_frame(&mut self, g: &doa2::ground::Ground) {
        if self.f.fd04 == 0xFF {
            self.f.fd04 = self.f.fd05;
        }
        let w = usize::from(self.f.e4e4);
        if w < 2 {
            let (me, foe) = (self.s(w), self.s(w ^ 1));
            if foe.state == 0 {
                if foe.health == 0 {
                    self.ko_down(w ^ 1);
                } else if self.f.e4f1 == 2 {
                    if foe.fcf0 == 0 {
                        self.me(w ^ 1).fcf0 = 1;
                        self.set_action(0xAC, w ^ 1, 0);
                    } else if foe.action != 0xAC {
                        self.me(w ^ 1).fcf0 = 0;
                    }
                }
            }
            if self.f.e312 == 0 && me.state == 0 && matches!(me.action, 0 | 0xC6) && me.fcf0 == 0 {
                self.win_turn(w, g);
                self.me(w).fcf0 = 1;
                if self.f.e2e2 != 9 {
                    self.set_action(me.fd00, w, 0);
                }
                self.me(w ^ 1).b53 = 0;
            }
        }
        for p in 0..2 {
            let s = self.s(p);
            if self.f.e312 == 1 || p != w && s.health == 0 {
                continue;
            }
            match s.state {
                0xC => {
                    let a = self.c.fight.win_state_c.get(usize::from(s.b37) + if s.b35 == 0 { 0 } else { 4 }).copied().unwrap_or(0);
                    self.set_action(a, p, 0);
                }
                9 if s.action.wrapping_sub(0x23B) < 2 => self.move_end(p),
                0 if s.action == 0xC7 => self.set_action(0xD, p, 0),
                0 if s.chr == 7 && s.action == 0xE4 => self.set_action(0xEB, p, 0),
                0xD if s.chr == 0x11 && s.action == 0x110 => self.set_action(0x11B, p, 0),
                _ => {}
            }
            self.walk_stop(p);
        }
    }

    /// 0x2C1388: `p` standing (state 0, actions 0 / 0xC6) at 0 health goes down (next 0xD1), else no next action.
    fn ko_down(&mut self, p: usize) {
        let s = self.s(p);
        let m = self.me(p);
        m.next = if s.state == 0 && matches!(s.action, 0 | 0xC6) && s.health == 0 { 0xD1 } else { NONE };
        (m.b59, m.b41) = (0, 0);
    }

    /// 0x2C6B50: `p`'s walk (0x15..0x24) stops.
    fn walk_stop(&mut self, p: usize) {
        let s = self.s(p);
        if s.state == 0 && (0x15..0x25).contains(&s.action) {
            self.set_action(if s.action < 0x1D { s.action + 0x10 } else { s.action + 8 }, p, 0);
            self.me(p).gbd0 = 0;
        }
    }

    /// 0x2C7648: winner `w` off the walls (0x2C73C8) and turned (+0x14, +0x1C) to the point its pose faces
    /// (crate::dead_or_alive::doa2::camera::win_eye), [64FB68] 3. shortcut: no view records (0x21EBE0's stack left as it was): no turn
    fn win_turn(&mut self, w: usize, g: &doa2::ground::Ground) {
        self.off_walls(w, g);
        let pose = self.s(w).fd00;
        if let Some(e) = doa2::camera::win_eye(self.f, self.c, g, w, pose) {
            let s = self.s(w);
            let a = u32::from(atan2(-(e[2] - s.pos[2]), e[0] - s.pos[0]));
            let m = self.me(w);
            (m.b14, m.b1c) = (a, a);
        }
        self.me(w).fb68 = 3;
    }

    /// 0x2C73C8: on a stage without walls (kinds 0x13 / 0x18 / 0x1F, or [64E32D]) `w` (and its kept position) halfway
    /// to the middle; else pushed off a wall (0x307D18) to 2.5 away, then to 1.5; +0x3A 0.
    fn off_walls(&mut self, w: usize, g: &doa2::ground::Ground) {
        let open = self.f.e32d == 0 && !matches!(self.f.e2e0, 0x13 | 0x1F | 0x18);
        let m = self.me(w);
        let push = |m: &mut Side, x: f32, z: f32| {
            m.kept = [m.kept[0] + x, m.kept[1] + 0.0, m.kept[2] + z];
            (m.pos[0], m.pos[2]) = (m.pos[0] + x, m.pos[2] + z);
        };
        if open {
            let (x, z) = (-m.pos[0] * 0.5, -m.pos[2] * 0.5);
            push(m, x, z);
        } else {
            for to in [2.5f32, 1.5] {
                let wall = g.nearest(m.pos[0], m.pos[2], 3);
                if wall.kind < 8 || wall.dist >= to {
                    break;
                }
                let by = to - wall.dist;
                let (x, z) = (by * sin16(wall.angle as i32), by * cos16(wall.angle as i32));
                push(m, x, z);
            }
        }
        m.b3a = 0;
    }

    /// 0x2C76E8: state 0xD with [64FCF0] set on the action [64FD00].
    fn rising_again(&self, p: usize) -> bool {
        let s = self.s(p);
        s.state == 0xD && s.fcf0 == 1 && s.action == s.fd00
    }

    /// 0x2CA318 (states 8 / 9: hit, falling): the next action after a hit, the fall's end, the reaction's speed.
    fn hit(&mut self, p: usize) {
        let s = self.s(p);
        let mut handled = false;
        if s.action.wrapping_sub(0x23B) < 2 && s.health != 0 && s.fac8 >= 10 {
            if s.next == NONE {
                self.move_end(p);
            } else {
                self.set_action(s.next, p, 0);
            }
            handled = true;
        }
        if !handled {
            let s = self.s(p);
            if s.b3b == 1 || s.b46 == 4 {
                self.me(p).b46 = 0;
                self.move_end(p);
            }
            // shortcut: [64FBA0] 2 / 4 with [64FC10] 1 (holds) runs 0x2A00B8 and a distance test (0x3A4C78); port
            // with holds
        }
        let s = self.s(p);
        if s.b48 == 1 && s.next != NONE {
            let m = self.me(p);
            (m.b60, m.b32) = (1, 0);
            self.neutral(p);
        }
        let s = self.s(p);
        if s.state == 8 && s.next != NONE && self.state_of(s.next, p) == 5 {
            if s.e310 != 0 {
                self.me(p).next = NONE;
            } else {
                let b = self.record16_now(p)[4];
                let wait = if b != 0xFF { u16::from(b) } else { 7 };
                if s.fac8 >= wait && !self.turned(p) {
                    let m = self.me(p);
                    (m.b32, m.fb58) = (0, 1);
                    self.neutral(p);
                }
            }
        }
        let s = self.s(p);
        if s.b54 == 1 {
            // a K.O.'s fall (or [64E5A9]): turned along the way from the chest (0x48F2F0) and down by [64E5A9] / +0x35
            if self.f.e5a9 != 0 || s.b22 >= s.health {
                let yaw = self.turn_from_chest(p);
                if s.b5b & 0x80 != 0 && s.b22 < s.health {
                    self.wake(p);
                } else {
                    self.me(p).b45 = 0;
                    if s.health == 0 || (self.f.e4e1 == 1 && s.b22 >= s.health) {
                        if s.b35 != 0 {
                            let (m, back) = (self.me(p), yaw.wrapping_sub(0x8000) & 0xFFFF);
                            (m.b14, m.b1c) = (back, back);
                        }
                        self.fall(if s.b35 == 0 { 0x1A6 } else { 0x1A7 }, p);
                    } else if self.f.e5a9 == 1 || self.f.e5a9 == 2 {
                        self.fall(0x1A4 + 2 * u16::from(self.f.e5a9 == 2) + u16::from(s.b35 != 0), p);
                    }
                }
            }
        } else if s.b4b == 1 && s.state != 0xC && s.b52 != 0xF && s.fc98 == 1 {
            self.me(p).fc98 = 0;
            let kept = |a: u16| self.c.fight.keep_hit.contains(&a);
            let b5b = if kept(s.was2.b2c) || (s.was2.b2c != s.was.b2c && kept(s.was.b2c)) || s.b22 >= s.health { 0 } else { s.b5b };
            self.me(p).b5b = b5b;
            if b5b & 0x80 != 0 {
                self.turn_from_chest(p);
                self.wake(p);
            }
        }
        let s = self.s(p);
        if s.state != 9 || s.action >= 0xE6 || s.b48 != 0 {
            return;
        }
        let late = if s.fb18 != 0 { self.f.fd08 } else { 0.0 };
        self.reaction_speed(p, 2, late);
    }

    /// 0x2CA140 (state 7: guarding): the move's end, the next action, the guard reaction's speed.
    fn guard(&mut self, p: usize) {
        if self.s(p).b3b == 1 {
            self.move_end(p);
        }
        let s = self.s(p);
        if s.b48 == 1 && s.next != NONE {
            if (s.next == 2 && s.b34 == 0) || (s.next == 0xC && s.b34 == 1) {
                self.me(p).next = NONE;
            } else {
                let m = self.me(p);
                (m.b32, m.b60) = (0, 1);
                self.neutral(p);
            }
        }
        let s = self.s(p);
        if s.state == 7 && s.action < 0xE6 && s.b48 == 0 {
            self.reaction_speed(p, 1, 0.0);
        }
    }

    /// 0x2CA22C / 0x2CA878: +0x10 so the reaction (its record's byte 4 frames, else 15) lasts as long as the foe's
    /// attack has left (its frame data, less the attack record's byte 0x1E + `cut`, plus `late`).
    fn reaction_speed(&mut self, p: usize, cut: usize, late: f32) {
        let foe = p ^ 1;
        let b = self.record16_now(p)[4];
        let goal = if b != 0xFF { f32::from(b) } else { 15.0 };
        let fs = self.bin(foe).frames.get(usize::from(self.s(foe).faa8)).copied().unwrap_or_default();
        self.f.e51[..4].copy_from_slice(&fs[..4]);
        let cut = self.bin(foe).attacks.get(usize::from(self.s(foe).fae0)).map_or(0, |r| r.r1e[cut] as i8);
        let n = (i32::from(self.f.e51[1]) + i32::from(self.f.e51[2]) - 1) as f32 + late - f32::from(cut);
        self.me(p).f10 = if 2.0 < n { (goal - 1.0) / (n - 1.0) } else { goal };
    }

    /// 0x2CA59C / 0x2CA7C0: +0x14 / +0x1C turned along the way from the chest (0x48F2F0) to `p` (back to it with +0x35).
    fn turn_from_chest(&mut self, p: usize) -> u32 {
        let s = self.s(p);
        let c = s.sk.joints[1];
        let (dz, dx) = if s.b35 == 0 { (s.pos[2] - c[2], s.pos[0] - c[0]) } else { (c[2] - s.pos[2], c[0] - s.pos[0]) };
        let yaw = u32::from(atan2(-dz, dx));
        let m = self.me(p);
        (m.b14, m.b1c) = (yaw, yaw);
        yaw
    }

    /// 0x2C0928: `p` wakes up by +0x5B: +0x37 its quarter (0x2C12F0), the wake-up of direction +0x5B & 0x7F (0x2032E8).
    fn wake(&mut self, p: usize) {
        self.me(p).b37 = self.facing_quarter(p);
        let a = doa2::chooser::wake_up(self.f, self.c, p, u16::from(self.s(p).b5b & 0x7F));
        self.set_action(a, p, 0);
    }

    /// 0x2BF908: `p` falls into `a` (0x1A4..0x1A7, a wall's reaction): no next action, its state, +0x46 1 when its record's byte 0xC is
    /// not 0xFF (0x2C0548), +0x3B 0, +0x3C 1.
    fn fall(&mut self, a: u16, p: usize) {
        let m = self.me(p);
        (m.next, m.action, m.b32) = (NONE, a, u8::from(a >= 0x25D));
        // 0x2BD9F8: byte 3 of its 16-byte record
        let state = self.record16_now(p)[3];
        let b46 = u8::from(self.record16(p, a)[0xC] != 0xFF);
        let m = self.me(p);
        (m.state, m.b46, m.b3b, m.b3c) = (state, b46, 0, 1);
    }

    /// 0x2CECC8: [64FB28] / [64FB58] by the hit state, and a combo's start (health, 40 frames) on the first hit.
    fn combo_watch(&mut self, p: usize) {
        let m = self.me(p);
        if m.fb58 == 0 && m.state != 8 {
            m.fb28 = 0;
        } else if m.state == 8 && m.action >= 0xE6 {
            m.fb28 = 2;
        }
        if m.state != 5 {
            m.fb58 = 0;
        }
        if m.fb28 == 0 && m.action < 0xE6 && m.state == 8 {
            (m.fb28, m.fb38, m.fb40, m.fb48, m.fb30) = (1, m.health, 0x28, 0xFF, 0);
        }
    }
}

/// 0x2949E8: the walls (crate::dead_or_alive::doa2::action::walls).
pub fn walls(f: &mut Fight, d: [&Fighter; 2], c: &Common, g: &doa2::ground::Ground) {
    Ac { f, d, c }.walls(g);
}

/// 0x29E078 (the physics task 0x29D428's second): per player the walks 0x2A0A90 (crate::dead_or_alive::doa2::action::hits).
pub fn walks(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    let mut a = Ac { f, d, c };
    for p in 0..2 {
        a.walk(p);
    }
}

/// 0x29D740 (the physics task 0x29D428's, between the fight logic and the motion task): the slides hits push their
/// victims back with (crate::dead_or_alive::doa2::action::hits).
pub fn slides(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    Ac { f, d, c }.slides();
}

/// 0x29DC38 (the physics task 0x29D428's fourth): the players in the air (crate::dead_or_alive::doa2::action::hits).
pub fn airborne(f: &mut Fight, d: [&Fighter; 2], c: &Common, g: &doa2::ground::Ground) {
    Ac { f, d, c }.airborne(g);
}

/// 0x2A1188: the push between the fighters (crate::dead_or_alive::doa2::action::push).
pub fn push(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    Ac { f, d, c }.push();
}

/// 0x2A1060 (the motion task's after the push): fighters over 6.0 apart each pulled to 6.0 from the foe's place
/// (0x531B80), not while 0x2C5D50 holds them ([64E312] 1, [64FBB0] / [64FBB1] 1 (0x2B95D8), [64FC80] 1, [64FC00] /
/// [64FC01], [64FBD8] / [64FBD9] 1, a side in state 0xD at 0xC3..0xC5, [64E4E1] 3..5).
pub fn apart(f: &mut Fight) {
    let held = f.e312 == 1 || f.sides.iter().any(|s| s.fbb0 == 1 || s.fc00 != 0 || s.fbd8 == 1 || (s.state == 0xD && (0xC3..=0xC5).contains(&s.action))) || f.fc80 == 1 || (3..=5).contains(&f.e4e1);
    let [a, b] = [f.sides[0].pos, f.sides[1].pos];
    let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
    if held || !(6.0 < (dx * dx + dz * dz).sqrt()) {
        return;
    }
    for p in 0..2 {
        let o = f.sides[p ^ 1].place[0];
        let s = &mut f.sides[p];
        let v = [s.pos[0] - o[0], 0.0, s.pos[2] - o[2], 0.0];
        if 6.0 < (v[0] * v[0] + v[2] * v[2]).sqrt() {
            let v = doa2::chains::resize(v, 6.0);
            (s.pos[0], s.pos[2]) = (v[0] + o[0], v[2] + o[2]);
        }
    }
}

/// 0x2CE0F8 (the fight frame's after 0x2C8BB0): per player [64FAC0] counts the move's frames; when a move starts
/// (+0x3C == 1) it sets the move +0x2C of the action and what the move starts with (turning, the hit record).
/// 0x2C7B18: the fight logic task's frame in the fight phase ([64E4E1] 1): the frame-before copies (0x2BFA08), the
/// hits, the state machines and the move start, then per player the frame's copies. shortcut: 0x2C56D8 (story modes), 0x2B5A50's (`walled`) parts, 0x2B4D68, 0x2CF7F8 and 0x2C2510 ([64EFB6]) are not ported yet
pub fn fight(f: &mut Fight, d: [&Fighter; 2], c: &Common, tiers: &[Ground]) {
    let Some(g) = doa2::ground(f, tiers) else {
        return;
    };
    let g: &Ground = &g;
    if f.e4e1 == 0 {
        // 0x2C7A64 (a round's start): 0x2C8638, the move start, no +0x54, [64FD04] 0xFF, the copies
        round_start(f, d, c, tiers);
        move_start(f, d, c);
        for s in &mut f.sides {
            s.b54 = 0;
        }
        f.fd04 = 0xFF;
        copies_end(f);
        return;
    }
    if f.e4e1 == 5 {
        // 0x2C7C68 (before the match's first round): only the copies
        copies_end(f);
        return;
    }
    if f.e4e1 == 3 {
        // 0x2C7BF0 (the replay): no next actions, [64FD05], then the per player copies
        for s in &mut f.sides {
            s.next = 0xFFFF;
        }
        f.fd05 = f.e4e0;
        copies_end(f);
        return;
    }
    if f.e4e1 == 2 {
        // 0x2C7A8C (the K.O.): the loser (both on a double K.O., [64E4E4] 2) goes down or stops walking; then as in
        // the fight. shortcut: 0x2C5570 (modes 5 / 9 / 0xA / 0xB / 0xD / 0xF) is not ported
        let mut a = Ac { f: &mut *f, d, c };
        let losers: &[usize] = match a.f.e4e4 {
            0 => &[1],
            1 => &[0],
            2 => &[0, 1],
            _ => &[],
        };
        for &p in losers {
            a.ko_down(p);
        }
        for &p in losers {
            a.walk_stop(p);
        }
    }
    let win = f.e4e1 == 4;
    if win {
        // 0x2C7C0C (the win): no next actions
        for s in &mut f.sides {
            s.next = 0xFFFF;
        }
    }
    Ac { f: &mut *f, d, c }.places();
    Ac { f: &mut *f, d, c }.face_foes();
    Ac { f: &mut *f, d, c }.take_damage();
    clear_flags(f);
    copies(f, d, c);
    if win || f.e452 != 1 && f.fbba < 2 {
        Ac { f: &mut *f, d, c }.hits(g);
    }
    if win {
        Ac { f: &mut *f, d, c }.win_frame(g);
    }
    Ac { f: &mut *f, d, c }.zones(tiers);
    // (a fall to the lower floor switches the ground)
    let Some(g) = doa2::ground(f, tiers) else {
        return;
    };
    frame(f, d, c, &g);
    move_start(f, d, c);
    if !win {
        // 0x2C7BD8
        f.x2eb3 = 0;
        for s in &mut f.sides {
            s.fcf0 = 0;
        }
    }
    f.fd05 = f.e4e0;
    copies_end(f);
}

/// 0x2C8638 (the fight logic in a round's start, a state machine on [652EB3]): 3 (the thread's start) both sides
/// action 0 and the reset; 0 both sides action 0 (0xA6 on [64E4DC] 1 but in the intro / [64EF60] / [64E35A] / [64E4E0]
/// 4), the reset, [64E32D] by the stage (0x2B6B80), 1; then (1) the moves ended (0x2C85D0) until both stand: 2; (2) the
/// fight frame without the hits. shortcut: [64E308] (the intro: 0x2C7060 / 0x2C7200), the pads' vibration 0x2CF718
/// (0x5B1E00) and in the modes 9 / 0xB / 0xD / 0xF [4898F0] are not ported; 0x2B5A50 / 0x2B4D68 as in `fight`.
fn round_start(f: &mut Fight, d: [&Fighter; 2], c: &Common, tiers: &[Ground]) {
    let mut a = Ac { f, d, c };
    match a.f.x2eb3 {
        3 => {
            a.f.x2eb3 = 0;
            a.set_action(0, 0, 0);
            a.set_action(0, 1, 0);
            reset(a.f);
            (a.f.e313, a.f.e32d) = (0, 0);
        }
        0 => {
            a.f.x2eb3 = 1;
            let f = &a.f;
            let k = if f.ef60 != 1 && f.e35a == 0 && f.e308 == 0 && f.e4e0 != 4 && f.e4dc == 1 { 0xA6 } else { 0 };
            a.set_action(k, 0, 0);
            a.set_action(k, 1, 0);
            reset(a.f);
            a.f.e32d = if matches!(a.f.e2e0, 5 | 0x13 | 0x15 | 0x28) { a.f.e313 } else { 0 };
        }
        _ => {}
    }
    if a.f.x2eb3 == 2 {
        Ac { f: &mut *f, d, c }.places();
        Ac { f: &mut *f, d, c }.face_foes();
        Ac { f: &mut *f, d, c }.take_damage();
        clear_flags(f);
        copies(f, d, c);
        Ac { f: &mut *f, d, c }.zones(tiers);
        let Some(g) = doa2::ground(f, tiers) else {
            return;
        };
        frame(f, d, c, &g);
        return;
    }
    for p in 0..2 {
        if a.f.sides[p].b3b == 1 {
            a.move_end(p);
        }
    }
    if a.f.e308 != 0 {
        // the match's intro: the side [64E308] - 1 shows itself once standing (0x2C7060; shortcut: the modes 9 / 0xB /
        // 0xD / 0xF's 0x2C7200 are not ported)
        let p = usize::from(a.f.e308 - 1) & 1;
        if a.f.ef5c == 0 && a.f.sides[p].state == 0 {
            a.f.sides[p].fb68 = 3;
            let k = intro_action(a.f, c, p);
            a.set_action(k, p, 0);
            a.set_action(0, p ^ 1, 0);
        }
        for s in &mut a.f.sides {
            s.next = NONE;
        }
        return;
    }
    let [s, t] = a.f.sides;
    if s.state == 0 && s.action == 0 && t.state == 0 && t.action == 0 {
        a.f.x2eb3 = 2;
    }
    for s in &mut a.f.sides {
        s.next = NONE;
    }
}

/// 0x2C7D08: a round's reset of the players' fight flags (and 0x2BD758's, 0x2C61C8's), the reaction set up and the
/// copies a frame and two before taken from the players. shortcut: the fields commands::Side does not hold are left out.
fn reset(f: &mut Fight) {
    for p in 0..2 {
        let foe = f.sides[p ^ 1].b61;
        let s = &mut f.sides[p];
        (s.fb60, s.fa98, s.faa0, s.fc98, s.faf0, s.faf8, s.fb00, s.fb08, s.x2ea8, s.fb28) = (0, 0, 0, 1, 0, 0.0, 0, 0, 0, 0);
        (s.fb30, s.fb38, s.fb40, s.fb48, s.fb50, s.fb58, s.sc.fb10, s.fb18, s.fb20, s.fb61) = (0, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0);
        (s.fac0, s.fac8, s.fb68, s.fb70, s.fb78, s.fa90, s.fad0, s.fae0, s.fae8, s.x2ec0, s.x2eb0) = (0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0);
        (s.faa8, s.b50, s.b3d, s.b64, s.x750, s.x2eb8, s.fab0, s.fab8, s.x2ec8, s.x2ed0, s.x2ed8, s.x2ee0) = (0, 0, 0, 0, [0.0; 3], 0, 0, 0, 0, 0, 0, 0);
        (s.fb80, s.fb88, s.fb90, s.fb98, s.fba0, s.fba8, s.fbb0, s.fbb8, s.fbc8, s.fbd0, s.fbd8, s.fbe0, s.fbe8) = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
        (s.fc88, s.fbf0, s.fbf8, s.fc00, s.fc08, s.fc10, s.fc18, s.fc28, s.fc40, s.fc50, s.fc58, s.fc60, s.fc68) = (-1, 0, foe, 0, 0, 0, 0, 0, 0, 0xFF, 0, 0, 0);
        (s.fc78, s.fc90, s.fca0, s.fca8, s.sc.fcb0, s.fcc0, s.fcc8, s.fcd0, s.fcd8, s.fce0, s.fce8, s.fc20) = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0.0);
        (s.fc30, s.fc48) = (0, 0);
        s.hit = Hit { b14: s.b14, action: s.action, next: s.next, b32: s.b32, state: s.state, b36: s.b36, b3a: s.b3a, b3c: s.b3c, b45: s.b45, b46: s.b46, b4b: s.b4b };
        s.was = Was { b34: s.b34, b3b: s.b3b, b46: s.b46, b4b: s.b4b, state: s.state, action: s.action, b14: s.b14, b1c: s.b1c, b2c: s.b2c, b64: s.b64 };
        s.was2 = s.was;
        // 0x2BD758, 0x2C61C8
        (s.fa80, s.x2e70, s.x2e78, s.x2e80, s.x2e88, s.x2e90, s.x2e98, s.x2ea0) = (0, 0, 0, 0, 0, 0, 0, 0);
        (s.fd00, s.fcf0) = (NONE, 0);
    }
    (f.fbea, f.x2eb2, f.e312, f.fbba, f.fbca, f.e51, f.fca2, f.fc80) = (-1, 0, 0, 0, -1, [0; 6], 0, 0);
    (f.fd04, f.fd05, f.fd06, f.x740) = (0, 0, 0, [0.0; 3]);
}

/// 0x2A1930 (the motion task's after the push): per player on the ground its height at its place (0x2A02F0), not
/// with [64FBB0] 1 off a raised floor (+0x4C 0), in state 1's 0x35 nor held back (0x2A00B8).
pub fn grounded(f: &mut Fight, d: [&Fighter; 2], c: &Common, g: &doa2::ground::Ground) {
    for p in 0..2 {
        let s = f.sides[p];
        if s.fbb0 == 1 && s.b4c == 0 || s.state == 1 && s.action == 0x35 || (Ac { f: &mut *f, d, c }).held_back(p) {
            continue;
        }
        let e312 = f.e312;
        let kept = s.b4c == 0 && (e312 == 0 && s.fbb0 == 1 || e312 == 1 && s.fbb0 != 2) || s.fbd8 == 1;
        f.sides[p].pos[1] = if kept { s.f490 } else { g.height(s.pos[0], s.pos[2]) };
    }
}

/// 0x2A0210: per player the ground's height under it [64F490 + 4p] (0x305668), but not with [64FBD8] 1, nor without
/// +0x4C with [64E312] 0 and [64FBB0] 1 or [64E312] 1 and [64FBB0] not 2.
pub fn ground_heights(f: &mut Fight, g: &doa2::ground::Ground) {
    let e312 = f.e312;
    for s in &mut f.sides {
        let skip = s.b4c == 0 && (e312 == 0 && s.fbb0 == 1 || e312 == 1 && s.fbb0 != 2);
        if !skip && s.fbd8 != 1 {
            s.f490 = g.height(s.pos[0], s.pos[2]);
        }
    }
}

/// 0x29D6D8: the physics reset: [64E314] 1.0, per player (0x29D500) its walk records 0x532640, its speeds, places,
/// flights, slides and landing places (0x531C00) 0. shortcut: the fields commands::Side does not hold are left out.
pub fn reset_physics(f: &mut Fight) {
    f.e314 = 1.0;
    for s in &mut f.sides {
        s.x1c00 = [0.0; 3];
        (s.moved, s.f4f0, s.vel, s.f468, s.f490, s.x2e28, s.f4d8, s.f4e0, s.f4e8, s.f4f8) = ([0.0; 2], 0x532640, [0.0; 3], 0, 0.0, 0, 0, 0.0, 0, 0);
        (s.kept, s.flown, s.place) = ([0.0; 3], [0.0; 3], [[0.0; 3]; 2]);
    }
}

/// 0x2C7C68: per player the frame's copies at the fight logic's end.
fn copies_end(f: &mut Fight) {
    for s in &mut f.sides {
        (s.b50, s.b3d, s.b64, s.fa98, s.faa0) = (s.x2ec0.into(), s.fae8, s.fba0, s.action, s.b3c.into());
        if s.b5f == 1 {
            (s.fcd8, s.fce0) = (0, 0);
        }
    }
}

/// 0x2C8930's loop (after 0x2BDC60 and 0x2CD8C0): per player the frame's flags cleared by
/// its state (+0x54, +0x5A, +0x5F, +0x60, [652EA8], [64FCB0]; [64FB08] but in steps / 0xE; the foe's +0x5D unless
/// hit / down ([64FB58], [64FB60]) or [64FB90] with the copy 0x5AE5A0's +0x64 1; [64FC98] 1 with [64FAF0], +0x5B 0
/// out of 9..0xB / 0xF), [64FB60] = [64FB61], [64FB61] 1 on +0x4B 1 or 9's actions 0x1DC..0x1FA (else both 0),
/// [64FBB8] the hit's +0x40 1 / 2 / 4 in 8 / 9, [64FBE0] 0 out of 0xA / 0xB.
fn clear_flags(f: &mut Fight) {
    for p in 0..2 {
        let st = f.sides[p].state;
        let s = &mut f.sides[p];
        (s.x2ea8, s.sc.fcb0, s.b54, s.b5a, s.b5f, s.b60) = (0, 0, 0, 0, 0, 0);
        if !(2..=3).contains(&st) && st != 0xE {
            s.fb08 = 0;
        }
        let foe_free = !(st == 9 && s.fb60 != 1) && !(st == 8 || s.fb58 != 0 || st == 0xA || st == 0xB);
        let foe_free_too = s.fb90 == 1 && s.fbb0 == 0 && s.was2.b64 == 1;
        if !matches!(st, 9 | 0xF | 0xA | 0xB) {
            (s.fc98, s.faf0, s.b5b) = (1, 0, 0);
        }
        s.fb60 = s.fb61;
        if (st == 9 && s.action.wrapping_sub(0x1DC) < 0x1F) || s.b4b == 1 {
            s.fb61 = 1;
        } else {
            (s.fb61, s.fb60) = (0, 0);
        }
        if (8..=9).contains(&st) {
            if matches!(s.b40, 1 | 2 | 4) {
                s.fbb8 = 1;
            }
        } else {
            s.fbb8 = 0;
        }
        if !(0xA..=0xB).contains(&st) {
            s.fbe0 = 0;
        }
        if foe_free || foe_free_too {
            f.sides[p ^ 1].b5d = 0;
        }
    }
}

/// 0x2BFA08: per player, when the action changed since the frame's end, its throw / hold kind and hit record; the
/// struct's copies a frame (0x5AE4D0) and two (0x5AE5A0) before; 0x2C0E98; Gen Fu's 0xDA on the ground with [64E248].
fn copies(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    let mut a = Ac { f, d, c };
    for p in 0..2 {
        if a.s(p).fa98 != a.s(p).action {
            a.throw_kind(p);
            a.hit_record(p);
        }
        let s = a.me(p);
        s.was2 = s.was;
        s.was = Was { b34: s.b34, b3b: s.b3b, b46: s.b46, b4b: s.b4b, state: s.state, action: s.action, b14: s.b14, b1c: s.b1c, b2c: s.b2c, b64: s.b64 };
        a.settled(p);
        let s = a.me(p);
        if s.chr == 6 && s.state == 0xD && s.action == 0xDA && s.e248 == 1 {
            s.fcc8 = 1;
        }
    }
}

/// 0x5AC4C8: the turns of the down actions 0x40..0x67 by (action - 0x40) & 7 (0x2BE2B8).
const DOWN_TURNS: [i32; 8] = [0x8000, 0, -0x4000, 0x4000, 0, 0x8000, -0x4000, 0x4000];

impl Ac<'_> {
    /// 0x2BDC60 (0x2C8930's first): per player, on a new action [64FB70] (a turn pending: +0x14 != +0x18, or a step
    /// 3 on [64FB78] but 0xA4 / 0xA5); then, unless tests 0 / 1 with the fighters within 1.0, 3, 8 or a step's turn
    /// (0x2BE6D8), the turn towards the foe (0x2BE2B8): test 2 kind 1; steps 2 / 3 / 0xE kind 1 when [64E438] and the
    /// foe in guard / hit (7..9, 0xF) but not [64FC60] (and Bass's 0x111); neutral kind 0; others with +0x55 kind 2.
    fn face_foes(&mut self) {
        for p in 0..2 {
            let s = self.s(p);
            if s.fac0 == 1 {
                let st3 = s.fb78 == 1 && s.state == 3 && s.action != 0xA4 && s.action != 0xA5;
                self.me(p).fb70 = u8::from(st3 || s.b14 != s.b18);
            }
            let near = self.f.e45c <= 1.0;
            if (self.test(p, 0) && near) || (self.test(p, 1) && near) {
                continue;
            }
            if self.test(p, 2) {
                self.face_turn(p, 1);
                continue;
            }
            if self.test(p, 3) || self.test(p, 8) || self.step_turn(p) {
                continue;
            }
            let (s, foe) = (self.s(p), self.s(p ^ 1));
            match s.state {
                2 | 3 | 0xE => {
                    if s.sc.e438 == 1 && ((7..=9).contains(&foe.state) || foe.state == 0xF) && s.fc60 == 0 && !(s.chr == 9 && s.action == 0x111) {
                        self.face_turn(p, 1);
                    }
                }
                0x10 | 5 => {}
                0 => self.face_turn(p, 0),
                _ if s.b55 == 1 => self.face_turn(p, 2),
                _ => {}
            }
        }
    }
    /// 0x2BE2B8: `p` turns towards the foe (0x2BE630) by `kind`; kind 2: down actions 0x40..0x67 (not +0x3B 1) turn
    /// to their side of the way to the foe (0x5AC4C8, mirrored by [64E440]) by at most kind 3's; 0xCA..0xCD and step
    /// 0x3E (not +0x3B 1) turn kind 2 / 0 from +0x1C with [64FB70].
    fn face_turn(&mut self, p: usize, kind: i32) {
        if kind != 2 {
            return self.towards(p, kind);
        }
        let s = self.s(p);
        let a = s.action;
        if s.state == 0xD && (0x40..0x68).contains(&a) && s.b3b != 1 {
            let at = s.b14.wrapping_sub(if p == 0 { 0 } else { 0x8000 }).wrapping_sub(u32::from(self.f.e460)) as i32;
            let t = DOWN_TURNS[usize::from(a - 0x40) & 7];
            let t = if s.sc.e440 == -1 { -t } else { t }.wrapping_add(at);
            let by = self.limit(p, 3, (0x8000i32.wrapping_sub(t) & 0xFFFF) - 0x8000);
            self.add_yaw(p, by);
        } else if (s.state == 0xD && (0xCA..0xCE).contains(&a) && s.b3b != 1) || (s.state == 1 && a == 0x3E && s.b3b != 1) {
            let m = self.me(p);
            (m.b18, m.fb70) = (m.b1c, 1);
            self.towards(p, if s.state == 0xD { 2 } else { 0 });
        }
    }
    /// +0x14 / +0x18 / +0x1C turned by `by`.
    fn add_yaw(&mut self, p: usize, by: i32) {
        let m = self.me(p);
        for y in [&mut m.b14, &mut m.b18, &mut m.b1c] {
            *y = y.wrapping_add_signed(by) & 0xFFFF;
        }
    }
    /// 0x2BE630: with the fighters 0.25 or more apart, `p` turns towards the foe (0x2BE948 kind 0) by at most kind's.
    fn towards(&mut self, p: usize, kind: i32) {
        if 0.25 <= self.f.e45c {
            let by = self.limit(p, kind, self.to_foe(p, 0));
            self.add_yaw(p, by);
        }
    }
    /// 0x2BE4D0: turn `d` of `p` limited by kind (0 0x444, 1 0x888, 2 (frames in the action - 8) / 2 degrees, 3 the same
    /// unhalved up to 0xAAA, else 0x444); 0 when it is more than 0x6AAA either way.
    fn limit(&self, p: usize, kind: i32, d: i32) -> i32 {
        if (d.wrapping_add(0x6AAA) as u32) > 0xD554 {
            return 0;
        }
        let fix = |v: f32| (f64::from(v) * 65536.0 / 360.0) as i32;
        let n = i32::from(self.s(p).fac0) - 8;
        let lim = match kind {
            1 => 0x888,
            2 => fix(n as f32 * 0.5).max(0),
            3 => fix(n as f32).clamp(0, 0xAAA),
            _ => 0x444,
        };
        d.clamp(-lim, lim)
    }
    /// 0x2BE948: the turn from `p`'s yaw (0x2BE8D8) to the foe: kind 1 from the motion's root (0x52FEE0's x along the
    /// yaw +0x14), else the way between them [64E460]; as s16.
    fn to_foe(&self, p: usize, kind: i32) -> i32 {
        let (s, foe) = (self.s(p), self.s(p ^ 1));
        let at = if kind == 1 {
            let r = s.mp.last[0];
            let x = s.pos[0] + r * sin16(s.b14 as i32);
            let z = s.pos[2] + r * cos16(s.b14 as i32);
            u32::from(atan2(-(foe.pos[2] - z), foe.pos[0] - x))
        } else {
            u32::from(self.f.e460).wrapping_add(if p == 1 { 0x8000 } else { 0 })
        };
        let yaw = self.yaw(p);
        ((at.wrapping_sub(yaw & 0xFFFF).wrapping_sub(0x8000) & 0xFFFF) as i32) - 0x8000
    }
    /// 0x2BE8D8: `p`'s yaw: +0x18 while a turn is pending, else +0x14 (half a turn more on [652E90] when [64FB68] < 2).
    fn yaw(&self, p: usize) -> u32 {
        let s = self.s(p);
        if s.fb70 == 1 {
            s.b18
        } else if s.fb68 < 2 && s.x2e90 == 1 {
            s.b14.wrapping_add(0x8000)
        } else {
            s.b14
        }
    }
    /// 0x2BE6D8: in a step (2 / 3 / 0x10), the fighters 0.25 or more apart, the foe not getting up (0x2C1658) and the
    /// foe within 0x6AAA of the motion root's way: `p` turns the rest of it over the action's frames left (bin [20]: to
    /// its first, or its sixth when set and later) twice as fast, at most a quarter of what is left of a half turn.
    fn step_turn(&mut self, p: usize) -> bool {
        let s = self.s(p);
        if !(0.25 <= self.f.e45c) || !((2..=3).contains(&s.state) || s.state == 0x10) || self.foe_rising(p) {
            return false;
        }
        let d = self.to_foe(p, 1);
        if (d.wrapping_add(0x6AAA) as u32) > 0xD554 {
            return false;
        }
        self.frames_of(s.action, p);
        let (first, sixth, now) = (self.f.e51[0], self.f.e51[5], s.fac0);
        if first < now || (sixth != 0 && now >= sixth) {
            return false;
        }
        let left = if sixth == 0 || first < sixth { i32::from(first) - i32::from(now) + 1 } else { i32::from(sixth) - i32::from(now) };
        let mut by = (d.checked_div(left).unwrap_or(0) as f32 * 2.0) as i32;
        if d >= 0 {
            let lim = (0x8000 - d) as f32 * 0.25;
            if lim < by as f32 {
                by = lim as i32;
            }
        } else {
            let lim = -((d + 0x8000) as f32 * 0.25);
            if (by as f32) < lim {
                by = lim as i32;
            }
        }
        self.add_yaw(p, by);
        true
    }
    /// 0x2C0E98: [64FC60] 1 when `p` has stood low (+0x4B 2 or 3, +0x36 1, sidesteps / state 0xE on +0x42 1..2, a hit
    /// that falls (0x2C3748)) — the counted ones ([64FC68]) from their 10th frame on, a sidestep not in its last 9.
    fn settled(&mut self, p: usize) {
        let s = self.s(p);
        let (mut on, mut count) = (false, false);
        if s.b4b == 2 || s.b36 == 1 {
            on = true;
        } else if s.state == 9 {
            if s.fb60 != 1 {
                on = s.b4b == 3 || self.record16_now(p)[0xC] != 0xFF;
            }
        } else if s.b4b == 3 {
            (on, count) = (true, true);
        } else if (1..=2).contains(&s.state) || s.state == 0xE {
            on = s.b42.wrapping_sub(1) <= 1;
            count = on;
        }
        if !count {
            self.me(p).fc68 = 0;
        } else {
            let n = self.c.sidesteps.get(usize::from(s.b43) * 3 + usize::from(s.b44)).map_or(0, |x| x.0 as i32 + 2);
            let m = self.me(p);
            m.fc68 = m.fc68.wrapping_add(1);
            if m.fc68 < 10 {
                on = false;
            } else if s.state == 1 && ((0x30..0x33).contains(&s.action) || s.action == 0x38) {
                // 0x2A1C60: n = the sidestep's frames (0x5324C0 by +0x43, +0x44) + 2
                if n - 9 < i32::from(m.fc68) {
                    on = false;
                }
            }
        }
        self.me(p).fc60 = u8::from(on);
    }
}

pub fn move_start(f: &mut Fight, d: [&Fighter; 2], c: &Common) {
    let mut a = Ac { f, d, c };
    for p in 0..2 {
        a.me(p).fac0 = a.s(p).fac0.wrapping_add(1);
        if a.s(p).b3c == 1 {
            a.me(p).fac0 = 1;
            let s = a.me(p);
            (s.x2e90, s.x2e98) = (s.x2e80, s.x2e88);
            a.action_fixes(p);
            a.me(p).b2c = a.move_of(p);
            a.turn_around(p);
            a.move_swaps(p);
            a.turn_at_start(p);
            a.hit_record(p);
        }
        a.me(p).fac8 = a.s(p).fac0;
    }
}

impl Ac<'_> {
    /// 0x2C0638: the move of `p`'s action (its record's, the thrower's when thrown; the 16-byte one's in states 7..9 /
    /// 15; state 5's 0x72 / 0x73 take the next / the one before by the side it faces).
    fn move_of(&self, p: usize) -> u16 {
        let s = self.s(p);
        let who = if s.b32 == 1 { p ^ 1 } else { p };
        if (7..=9).contains(&s.state) || s.state == 15 {
            let r = self.record16(who, s.action);
            return u16::from_le_bytes([r[0], r[1]]);
        }
        let m = self.record(who, s.action)[0];
        if s.state != 5 || !(0x72..=0x73).contains(&s.action) {
            return m;
        }
        let side = (p == 0) ^ (self.f.e45a == 0) ^ (s.b3a == 0);
        match (side == (s.x2e98 != 0), s.action) {
            (true, 0x72) => m.wrapping_add(1),
            (true, _) => m.wrapping_sub(1),
            _ => m,
        }
    }
    /// 0x2C27A8: the action's fixes and the move's globals.
    fn action_fixes(&mut self, p: usize) {
        let s = self.s(p);
        if s.chr == 8 && s.state == 0x10 && s.action == 0x119 && s.x12d0 == 4 {
            self.me(p).action = 0x11C;
        }
        // 0x2C2518: in state 0xF the character's swaps by the foe's character
        let s = self.s(p);
        if self.c.fight.swap_by_character.get(usize::from(s.chr)).is_some_and(|&b| b != 0) && s.state == 0xF {
            let foe = self.s(p ^ 1).chr;
            if let Some(r) = self.c.fight.swaps.iter().find(|r| (r[0] == 0xFF || r[0] == u16::from(foe)) && r[2] == s.action) {
                self.me(p).action = r[3];
            }
        }
        if self.s(p).state == 7 {
            if self.s(p ^ 1).fb68 < 2 {
                self.me(p).fc58 = 0;
            } else if self.s(p).fc58 != 0 {
                self.me(p).action = self.s(p).action.wrapping_add(0xF);
            }
            self.me(p).fc58 ^= 1;
        }
        self.throw_kind(p);
        let st = self.s(p).state;
        let x2ea0 = u8::from(st == 0xD && self.attack(p) == 1);
        let b62 = if st == 0 { self.attack(p) } else { 0xFF };
        let s = self.me(p);
        (s.x2ea0, s.b62) = (x2ea0, b62);
        if s.fbf0 == 0 || s.fba0 == 2 || s.fba0 == 4 || s.state == 0 {
            s.fba0 = 0;
        }
        if s.fba8 != 0 {
            s.fba0 = s.fba8;
        }
        if s.state == 0x10 {
            (s.x770, s.h24) = (s.pos, 0.0);
        }
        if s.was.state != 0xE {
            s.fc90 = 0;
        }
        if s.fbf0 == 0 {
            self.f.sides[p].fbf8 = self.f.sides[p ^ 1].b61;
        }
    }
    /// 0x2BF630: a throw's / hold's kind +0x4E, +0x38, +0x58 (states 2 / 3 / 0x10).
    fn throw_kind(&mut self, p: usize) {
        let st = self.s(p).state;
        if st == 0x10 {
            let k = self.b32_action(0xF, p);
            let s = self.me(p);
            (s.b4e, s.b38) = (k, 0);
        } else if (2..=3).contains(&st) {
            let at = self.bin(p).attacks.get(usize::from(self.attack(p))).cloned().unwrap_or_default();
            let s = self.me(p);
            (s.b4e, s.b38) = (u16::from(at.level & 3), at.level >> 2);
            // 0x2C1EB0: the hold class by u16 0x18
            let h = at.hold as u16;
            let b58 = match (h, s.b4e) {
                (0xFFFF, _) => 0xFF,
                (0xFFF5.., 2) => 2,
                (0xFFF5.., 3) => 4,
                (0xFFF5.., _) => 0,
                (0xFFEB.., 2) => 3,
                (0xFFEB.., 3) => 5,
                (0xFFEB.., _) => 1,
                _ => h as u8,
            };
            (s.b58, s.fae8, s.fa90) = (b58, 0, u32::from(s.was.state == 3));
        }
        self.me(p).fb70 = 0;
    }
    /// 0x2C11E8: action `k` of bin [32]'s 17 for `p`'s attack.
    fn b32_action(&self, k: u16, p: usize) -> u16 {
        if k == 0xFFFF {
            return 0xFFFF;
        }
        let i = usize::from(self.attack(p)) * 17 + usize::from(k);
        self.bin(p).b32.get(i).copied().unwrap_or(0xFFFF)
    }
    /// 0x2C1060: action `k` of bin [3]'s 6 for `p`'s attack (0x6E / 0x6F take the other one's attack's when the
    /// human's side has [48F9A2] clear).
    fn b3_action(&self, k: u16, p: usize) -> u16 {
        if k == 0xFF {
            return 0xFFFF;
        }
        let at = |a: u8| self.bin(p).b3.get(usize::from(a) * 6 + usize::from(k)).copied().unwrap_or(0xFFFF);
        let v = at(self.attack(p));
        if v != 0xFFFF {
            return v;
        }
        let s = self.s(p);
        // shortcut: the tag modes' (9 / 0xB / 0xD / 0xF with [64E3A8]) 0x203B68 side pick is not ported; port with tag
        let who = if s.b0 == 0 { p ^ 1 } else { p };
        if self.s(who).f9a2 != 0 || !(0x6E..=0x6F).contains(&s.action) {
            return v;
        }
        let other = if s.action == 0x6F { 0x6E } else { 0x6F };
        at(self.record(p, other)[3] as u8)
    }
    /// 0x2C4500: in state 9 a move of 0x5AC060 turns the player around (+0x45 remapped by 0x634830).
    fn turn_around(&mut self, p: usize) {
        self.me(p).fca0 = 0;
        let s = self.s(p);
        if s.state != 9 || ![1, 4, 6, 9, 0xB].contains(&s.b45) || !self.c.fight.turned_moves.contains(&s.b2c) {
            return;
        }
        let s = self.me(p);
        s.b45 = match s.b45 {
            1 => 0,
            4 => 3,
            6 => 5,
            9 => 8,
            _ => 0xA,
        };
        s.b14 = (s.b14 + 0x8000) & 0xFFFF;
        s.b18 = (s.b18 + 0x8000) & 0xFFFF;
        s.b1c = (s.b1c + 0x8000) & 0xFFFF;
        s.fca0 = 1;
    }
    /// 0x2C5B50: moves swapped at the start (0x2C4BF0: another action's move).
    fn move_swaps(&mut self, p: usize) {
        let s = self.s(p);
        let who = if s.b32 == 1 { p ^ 1 } else { p };
        let other = |a: u16| self.record(who, a)[0];
        let m = match (s.state, s.action) {
            (1, 0x35) if s.e350 != 0 => other(0x36),
            (1, 0x33) if self.f.e2e0 == 3 => other(0x34),
            (0xD, 0xC5) => other(0xBB),
            _ => return,
        };
        self.me(p).b2c = m;
    }
    /// 0x2C4290: turning to the foe at a move's start ([64FB68] 0 / 1 / 2: when it turns).
    fn turn_at_start(&mut self, p: usize) {
        let s = self.s(p);
        if s.x2ea0 == 1 {
            self.me(p).fb68 = 2;
        } else if (2..=3).contains(&s.state) || s.state == 0x10 {
            if s.fb68 != 0 {
                self.me(p).fb68 = 2;
                return;
            }
            self.frames_of(s.action, p);
            if self.f.e51[0] == 0 {
                self.turn_to_foe(p);
            } else {
                self.half_turn(p);
            }
            self.me(p).fb68 = 1;
        } else if [1, 0xE, 5, 0xD].contains(&s.state) {
            if s.fb68 == 0 || s.fb58 == 1 {
                self.turn_to_foe(p);
                self.me(p).fb68 = 1;
            } else {
                self.me(p).fb68 = 2;
            }
        } else if s.state != 0 {
            let s = self.me(p);
            (s.fb78, s.fb68) = (0, 2);
        } else {
            if self.test(p, 4) || self.test(p, 8) {
                self.turn_to_foe(p);
            } else if !self.test(p, 3) {
                self.half_turn(p);
            }
            let s = self.me(p);
            (s.fb68, s.fb78) = (0, 0);
        }
    }
    /// 0x2BEB70: turn by 0x2BE948 (the camera yaw [64E460], + 0x8000 for player 1, against 0x2BE8D8's yaw).
    fn turn_to_foe(&mut self, p: usize) {
        if self.s(p).x2e98 == 1 {
            self.me(p).b3a ^= 1;
        }
        let mut to = self.f.e460 as u32;
        if p == 1 {
            to += 0x8000;
        }
        let s = self.s(p);
        let from = if s.fb70 == 1 {
            s.b18
        } else if s.fb68 < 2 && s.x2e90 == 1 {
            s.b14 + 0x8000
        } else {
            s.b14
        };
        self.turn_by(p, to.wrapping_sub(from) as u16 as i16);
    }
    /// 0x2BEA48: when [652E98] is set (and [652E90] is not), turn by the character's 0x52F0C8 angle.
    fn half_turn(&mut self, p: usize) {
        if self.s(p).x2e90 == 1 {
            self.me(p).x2e98 = 0;
        }
        let s = self.s(p);
        if s.x2e98 != 1 {
            return;
        }
        let t = self.c.fight.turn_by_character.get(usize::from(s.chr)).map_or(0, |t| t[usize::from(s.b34 == 1)]);
        let mut by = i32::from(t) * 2 - 0x8000;
        if s.b3a == 1 {
            by = -by;
        }
        self.me(p).b3a ^= 1;
        self.turn_by(p, by as u16 as i16);
    }
    /// The three yaws += `by` (u16).
    fn turn_by(&mut self, p: usize, by: i16) {
        let s = self.me(p);
        for y in [&mut s.b14, &mut s.b18, &mut s.b1c] {
            *y = y.wrapping_add(by as u32) & 0xFFFF;
        }
        doa2::motion::turn_pose(&mut s.mp, by.into());
    }
    /// 0x2C2358: the hit record 0x4FADC8 + 0x30 p of a throw / hold starting (+0x16 the damage, +0 its kind).
    fn hit_record(&mut self, p: usize) {
        match self.s(p).state {
            2 | 3 => self.me(p).h16 = self.throw_damage(p, 9),
            0xE => {
                self.me(p).h00 = 4;
                self.me(p).h16 = self.throw_damage(p, 0xF);
                self.me(p).h2c = 0xFF;
            }
            0x10 => {
                let m = (0..14).fold(0, |m, k| m << 1 | u32::from(self.b32_action(k, p) != 0xFFFF));
                let h00 = match m {
                    0x3C00 => 1,
                    0x3C0 => 3,
                    0x3F => 4,
                    _ => 0xFF,
                };
                let s = self.me(p);
                (s.h00, s.h2c, s.h16) = (h00, 0xFF, 0);
            }
            5 => {
                let m = (0..6).fold(0, |m, k| m << 1 | u32::from(self.b3_action(k, p) != 0xFFFF));
                let h00 = match m {
                    0x3C => 0,
                    0x30 => 1,
                    3 => 3,
                    8 => 5,
                    4 => 6,
                    0xC => 2,
                    _ => 0xFF,
                };
                let s = self.me(p);
                (s.h00, s.h2c, s.h16) = (h00, 0xFF, 0);
            }
            _ => {}
        }
        // 0x2C2088
        self.me(p).h28 = u8::from(self.end_index(p) == 0x49);
    }
    /// 0x2C1F90: 0x2BFEB0 for the foe as if in state `st`, its hit count 1, `p`'s attack alone.
    fn throw_damage(&mut self, p: usize, st: u8) -> u16 {
        let q = p ^ 1;
        let (state, fad0) = (self.s(q).state, self.s(q).fad0);
        let (fae0, fc50) = (self.s(p).fae0, self.s(p).fc50);
        (self.f.sides[q].state, self.f.sides[q].fad0) = (st, 1);
        (self.f.sides[p].fae0, self.f.sides[p].fc50) = (self.attack(p), 0xFF);
        let v = self.damage(q);
        (self.f.sides[q].state, self.f.sides[q].fad0) = (state, fad0);
        (self.f.sides[p].fae0, self.f.sides[p].fc50) = (fae0, fc50);
        u16::from(v)
    }
    /// 0x2BFCA8: the bin and index of the throw (state 0xA) / hold record of `p`'s action: on a new action (+0x3C 1)
    /// the thrower's bin when thrown (+0x32), else +0x61's ([64FBF8] when thrown).
    fn thrown_at(&self, p: usize) -> (&Fighter, usize) {
        let s = self.s(p);
        let slot = match (s.b3c == 1, s.b32) {
            (true, 0) => p,
            (true, _) => p ^ 1,
            (false, 1) => usize::from(s.fbf8),
            (false, _) => usize::from(s.b61),
        };
        (self.bin(slot), usize::from(self.record(slot, s.action)[3] as u8))
    }
    /// 0x2BFCA8's record's damage list (its u32 +8).
    fn thrown_list(&self, p: usize) -> &[u8] {
        let (b, i) = self.thrown_at(p);
        let lists = if self.s(p).state == 0xA { &b.throw_lists } else { &b.hold_lists };
        lists.get(i).map_or(&[][..], |l| &l[..])
    }
    /// 0x2BFCA8's record's byte `k` (0x2BFDC0.. read bytes 4, 5, 0xC, 0xD).
    pub(super) fn thrown_byte(&self, p: usize, k: usize) -> u8 {
        self.thrown_rec(p)[k]
    }
    /// 0x2BFCA8's record (zeros: none).
    fn thrown_rec(&self, p: usize) -> [u8; 24] {
        let (b, i) = self.thrown_at(p);
        let recs = if self.s(p).state == 0xA { &b.throws } else { &b.holds };
        recs.get(i).copied().unwrap_or_default()
    }

    /// 0x2C9B48 (states 4 / 6 / 0xA / 0xB: throwing, thrown): a move's end (+0x3B 1, 0x2CE1C8); thrown with +0x4B 1
    /// the first time ([64FC98]) +0x5B kept only with the record's byte 5 (0x2BFDE0), not [64FC70], the damage below
    /// the health.
    /// With +0x3B 2 the next action: a throw's (state 4) or hold's (6) next step on both (0x2CEB08; the foe's own when
    /// it has one of that state too, the same state and is alive) while the foe is thrown, any other as is (0x2BF750);
    /// with the foe's +0x3B 2 a thrown alive one's next step against it.
    /// shortcut: +0x54 1 (0x2C9D54..) and +0x5B's 0x80 (0x2CA07C..) are not ported, [64FC70] (not kept) is taken as 0;
    /// the traces never reach them.
    fn throws(&mut self, p: usize, g: &Ground) {
        let q = p ^ 1;
        let (me, foe) = (self.s(p), self.s(q));
        if me.b3b == 1 {
            self.move_end(p);
        } else if me.b3b == 2 {
            if me.next != NONE {
                let k = self.state_of(me.next, p);
                if k == 4 || k == 6 {
                    if (0xA..=0xB).contains(&foe.state) {
                        let theirs = me.state == k && foe.next != NONE && self.state_of(foe.next, q) == k && foe.health != 0;
                        self.throw_next(if theirs { q } else { p }, g);
                    }
                } else {
                    self.set_action(me.next, p, 3);
                }
            }
        } else if foe.b3b == 2 && me.next != NONE && me.health != 0 {
            let k = self.state_of(me.next, p);
            if (k == 4 && me.state == 0xA && foe.state == 4) || (k == 6 && me.state == 0xB && foe.state == 6) {
                self.throw_next(p, g);
            }
        }
        let s = self.s(p);
        if !(0xA..=0xB).contains(&s.state) || s.b54 == 1 || s.b4b != 1 || s.b52 == 0xF || s.fc98 != 1 {
            return;
        }
        self.me(p).fc98 = 0;
        if self.thrown_byte(p, 5) == 0 || s.b22 >= s.health {
            self.me(p).b5b = 0;
        }
    }
    /// 0x2BFEB0: the damage `q` takes from a throw / hold (states 7..9 by [64FBA0], 0xF by the thrower's list, 0xA /
    /// 0xB by 0x2BFCA8's).
    fn damage(&self, q: usize) -> u8 {
        let (me, r) = (self.s(q), self.s(q ^ 1));
        let list = |l: &[u8]| {
            // shortcut: a count of 0 reads the byte before the list; the move start always counts 1
            match usize::from(me.fad0).checked_sub(1) {
                Some(i) if l.len() < 0x1F => l.get(i).copied().unwrap_or(0),
                _ => 0,
            }
        };
        let blocked = me.was.b64 == 4 && me.fbe0 != 0;
        match me.state {
            7..=9 => match me.fba0 {
                1 if blocked => 0,
                1 => me.fbd0.wrapping_add(if me.fc10 == 1 {
                    if me.fc40 != 0 {
                        5
                    } else {
                        10
                    }
                } else {
                    0
                }),
                4 => 0,
                3 => {
                    let v = u16::from(me.fbd0) + self.throw_bonus();
                    if u16::from(me.fbd0) >= me.health || v < me.health {
                        v as u8
                    } else {
                        (me.health as u8).wrapping_sub(1)
                    }
                }
                5 => me.fbd0,
                _ if r.state == 0xE => list(self.bin(q ^ 1).throw_damage.get(usize::from(r.fae0)).map_or(&[][..], |l| &l[..])),
                _ => {
                    let at = |i: u8| self.bin(q ^ 1).attacks.get(usize::from(i)).map_or(0, |a| a.damage);
                    let d = at(r.fae0);
                    if r.fc50 != 0xFF {
                        d.wrapping_add(at(r.fc50))
                    } else {
                        d
                    }
                }
            },
            0xF => list(self.bin(q ^ 1).throw_damage.get(usize::from(r.fae0)).map_or(&[][..], |l| &l[..])),
            0xA | 0xB => list(self.thrown_list(q)),
            _ => 0,
        }
    }
    /// 0x2CD8C0 (0x2C8930's second): a player hit (+0x56, then cleared; [64FAD0] its hit count) but in state 0xD
    /// takes the damage 0x2BFEB0 x the scale 0x2CDBD0 into +0x22 (the round task takes it off the health) and +0x26 (the
    /// combo's, from the first hit), the foe's hit record +0x16; the foe's [64FCD8] / [64FCE0] count the unscaled damage
    /// ([64FBA0] 0 / 2) or 0x2BFE40's (1); then a blow into a wall's [64FCE8].
    /// shortcut: [64FAD8], the hit record's +0x1C (the scale), the sound's [64E525] / [64E526] and the hold bonus
    /// (0x2B8EA0 kind 6: 0x2B46D8) are not kept; no trace reaches them yet.
    fn take_damage(&mut self) {
        for p in 0..2 {
            let (s, q) = (self.s(p), p ^ 1);
            if s.b56 == 0 {
                continue;
            }
            (self.me(p).fad0, self.me(p).b56) = (s.b56, 0);
            if s.state == 0xD {
                continue;
            }
            let raw = f32::from(self.damage(p));
            let dmg = (raw * self.scale(p, true)) as i32 as u16;
            let m = self.me(p);
            m.b22 = m.b22.wrapping_add(dmg);
            m.b26 = if m.fad0 < 2 { m.b22 } else { m.b26.wrapping_add(dmg) };
            let extra = match s.fba0 {
                0 | 2 => Some(raw as i32 as u16),
                1 if s.was.b64 == 4 && s.fbe0 != 0 => Some(0),
                1 if s.fc10 == 1 => Some(if s.fc40 != 0 { 5 } else { 10 }),
                1 => Some(0),
                _ => None,
            };
            let o = self.me(q);
            o.h16 = dmg;
            if let Some(v) = extra {
                o.fcd8 = v;
                o.fce0 = if s.fba0 == 1 { o.fce0.wrapping_add(v) } else { (f32::from(o.fce0) + raw) as i32 as u16 };
            }
            // 0x2CDA94: a blow into a wall's damage
            let w = self.s(p).fce8;
            if w != 0 {
                let m = self.me(p);
                (m.fce8, m.b22, m.b26) = (0, m.b22.wrapping_add(w), m.b26.wrapping_add(w));
                self.me(q).h16 = self.me(q).h16.wrapping_add(w);
            }
        }
    }
    /// 0x2B46D8: the extra damage by the round rule [64E2E0 + [64E34E]] (jump table 0x6342A0).
    fn throw_bonus(&self) -> u16 {
        match self.f.e2e0 {
            3 => 0x32,
            13 | 16 | 26 | 33 | 35 => 0x28,
            11 | 20 | 42 => 0x1E,
            19 | 40 => 0xA,
            30 => 0x3C,
            21 if (2..=3).contains(&self.f.e32d) => 0x28,
            _ => 0x14,
        }
    }
}

/// 0x2C6208: whether win test `t` holds for winner `w`: Leifang (5) in costume 2 / 5 by the CPU in mode 2 only for
/// 0xFC; else the foe's character `t`, 0xE1.. the story's stage [64E4CC] + 1 (a human in mode 2 before the match
/// ends), 0xFE / 0xFD the foe swaps actions or not (0x5AC088), 0xFF always.
fn win_test(f: &Fight, c: &Common, w: usize, t: u8) -> bool {
    let (me, foe) = (&f.sides[w], &f.sides[w ^ 1]);
    if me.chr == 5 && matches!(me.b2, 2 | 5) && f.e2e2 == 2 && me.b0 == 0 {
        return t == 0xFC;
    }
    let swaps = || c.fight.swap_by_character.get(usize::from(foe.chr)).copied().unwrap_or(0);
    match t {
        _ if foe.chr == t => true,
        0xE0..=0xEF if me.b0 == 1 => f.e2e2 == 2 && f.e4e0 == 0 && t & 0xF == f.e4cc.wrapping_add(1),
        0xFE => swaps() != 0,
        0xFD => swaps() == 0,
        0xFF => true,
        _ => false,
    }
}

/// 0x2C6E10: side `p`'s intro action: in VERSUS ([64E4E0] 1) the champion [64E4D6]'s by its wins in a row [64E4D7]
/// (0x5AD0E8: the first record with no more wins needed; Ryu (4) before Kasumi 0xD9, Bass (9) before Tina 0xDF and
/// Tina before Bass 0xD7), else the 7th of its win list (0x2C6358); Bass's 0xA6 before a foe of 0x5AC088 0xD9, Leon's
/// (0x18) 0xD9 on odd wins 0xDA. shortcut: the story's lists (mode 2, [64E4E0] 0: 0x5AD2F8 / 0x5AD460) are not ported.
fn intro_action(f: &Fight, c: &Common, p: usize) -> u16 {
    let t = &c.fight;
    let (me, foe) = (f.sides[p].chr, f.sides[p ^ 1].chr);
    let mut a = 0xFFFF;
    if f.e4e0 == 1 && p == usize::from(f.e4d6) {
        a = match (me, foe) {
            (4, 5) => 0xD9,
            (9, 1) => 0xDF,
            (1, 9) => 0xD7,
            _ => t.intro.get(usize::from(me)).and_then(|l| l.iter().find(|r| f.e4d7 >= r.0)).map_or(0xFFFF, |r| r.1),
        };
    }
    if a == 0xFFFF {
        a = t.win_lists.iter().find(|r| r.0 == me && win_test(f, c, p, r.1)).map_or(t.win_none, |r| r.2)[6];
    }
    if me == 9 && a == 0xA6 && t.swap_by_character.get(usize::from(foe)).is_some_and(|&b| b != 0) {
        0xD9
    } else if me == 0x18 && a == 0xD9 && f.e4d7 & 1 != 0 {
        0xDA
    } else {
        a
    }
}

/// 0x2C6400 (at the replay's end): the winner [64E4E4]'s win pose [64FD00] — on the match's last round its
/// character's first list entry whose test holds (0x5ACDB0), else one of the 7 of its list (0x2C6358: the first of
/// its character whose test holds, else 0x5ACC88): 3 / 4 for a round without damage taken by the foe at 0 (4 on the
/// last round but in mode 2 with [64E4E0] 0, or [64FD60] not 1), 7 (Gen Fu / Lei's own) on [64FCC8] or no double
/// down, else a random 0 / 1 past the one before ([64FCF8]); a human's held F / P / K pick 0 / 1 / 2 ([64FD06] 1);
/// Leifang's costumes 3, 6, 9, 0xB, 0xC turn 2 to 0 / 1, Ein (0x11) picks by the pad (a human: L 1, P.. 2, R 0, ..
/// 3) or a random of 3, Zack (1) in costume 5 / 6 0xAA / 0xAB to 0xD3 / 0xD4.
pub fn win_pose(f: &mut Fight, c: &Common, pads: [doa2::input::Pad; 2]) {
    let t = &c.fight;
    let w = if f.e4e4 < 2 { usize::from(f.e4e4) } else { 0 };
    let (me, foe) = (f.sides[w], f.sides[w ^ 1]);
    let last = me.b3 >= f.e4e5;
    let mut pose = 0xFFFF;
    if last {
        let list = t.win_last.get(usize::from(me.chr)).map_or(&[][..], |l| &l[..]);
        if let Some(&(_, a)) = list.iter().find(|&&(test, _)| win_test(f, c, w, test)) {
            pose = a;
        }
    }
    if pose != 0xFFFF {
        f.sides[w].fd00 = pose;
        return;
    }
    let list = t.win_lists.iter().find(|r| r.0 == me.chr && win_test(f, c, w, r.1)).map_or(t.win_none, |r| r.2);
    let mut i: i32 = -1;
    if me.e4e8 == me.health && foe.health == 0 {
        i = if !last || me.fd60 != 1 || f.e2e2 == 2 && f.e4e0 == 0 { 3 } else { 4 };
    }
    let seven = if me.fcc8 == 1 { i == -1 && me.chr == 6 } else { f.e453 == 0 && f.e454 == 0 && me.chr == 9 };
    if seven {
        i = 7;
    }
    if i < 0 {
        i = i32::from(f.rand() & 1);
        if i >= i32::from(me.fcf8) {
            i += 1;
        }
    }
    f.fd06 = 0;
    if me.b0 == 1 {
        let b = pads[w].held & 7;
        i = match b {
            1 | 3 => 0,
            2 | 6 => 1,
            4 | 5 => 2,
            _ => i,
        };
        if b != 0 {
            f.fd06 = 1;
        }
    }
    if me.chr == 5 && matches!(me.b2, 3 | 6 | 9 | 0xB | 0xC) && i == 2 {
        i = i32::from(me.fcf8 == 0);
    }
    pose = match i {
        0..7 => list[i as usize],
        _ if me.chr == 6 => 0xD4,
        _ if me.chr == 9 => 0xD3,
        _ => 0xA7,
    };
    if (0..3).contains(&i) {
        if me.chr == 0x11 {
            // shortcut: a human Ein's pick by the pad's L / R (0x5A5AE0 + 4 & 0xE0) is not ported (taken as none)
            let r = i32::from(f.rand() % 3);
            i = if r >= i32::from(me.fcf8) { r + 1 } else { r };
            pose = if i < 3 { list[i as usize] } else { 0xD4 };
        } else if me.chr == 1 && matches!(me.b2, 5 | 6) {
            pose = match pose {
                0xAA => 0xD3,
                0xAB => 0xD4,
                p => p,
            };
        }
        f.sides[w].fcf8 = i as u8;
    }
    f.sides[w].fd00 = pose;
}
