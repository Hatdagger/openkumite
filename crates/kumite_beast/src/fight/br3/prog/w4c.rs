//! The PS2 game's code ported by address (engine addition, `prog`): the ranking screen ("menu2", the task 0x1b0410).
//!
//! The task shows one of the three record tables (the page 0x20d6a8: 0 arcade 0x1f5628, 1 versus 0x1f5740, 2
//! survival 0x1f5858; ten 0x1c-byte entries: +0 the name, +0xc the time, +0x10 the wins, +0x14 the stages, +0x18 the
//! character) as twelve rows, each a 0x70-byte block from the pool 0x1f4e78 (+0x10 its position, +0x20 its target,
//! +0x30 its step per frame, +0x40.. its sprite tasks 0x1ae69c: +0x40.. the bars, +0x54 the portrait, +0x58 the
//! rank, +0x5c the record text, +0x60 the name, +0x64 the emblem): rows 0 (the champion), 1 and 2 (second and third)
//! and 3..9 (the others), 10 and 11 the caption bars ("RANKING" and the mode). Its step (+8, after the set up) runs
//! the rows' entrance one after the other (0x1b1ab0) and each row is laid out every frame (0x1b2f7c). Task data:
//! +0 state, +4 a timer (-1 at the start), +8 the page kind then the step, +0xc a countdown, +0x10 the texture set
//! isshiki/versus, +0x14 isshiki/message, +0x18..0x24 the background sprites, +0x28.. the twelve row blocks.
//!
//! State: none (the game's memory)

#![allow(clippy::too_many_arguments)]

use super::super::Machine;

/// The sprite spawn position vector (x, y, z, w) 0x1ae69c reads; the scale vector follows at +0x10.
const POS: u32 = 0x001f_4070;
/// The sprite spawn scale vector (x, y, 0, 1).
const SCALE: u32 = 0x001f_4080;
/// The memory pool the row blocks come from.
const POOL: u32 = 0x001f_4e78;
/// The table page shown (0 arcade, 1 versus, 2 survival).
const PAGE: u32 = 0x0020_d6a8;
/// The page as it was when the screen started.
const PAGE_SAVED: u32 = 0x0020_d6ac;
/// The current record table (0x1c-byte entries).
const TABLE: u32 = 0x0020_dfd0;
/// The frame counter of the screen's wait (its DEMONSTRATION caption blinks by it).
const BLINK: u32 = 0x0020_dfd8;

impl Machine {
    /// The spawn position vector set to (x, y, z, 1).
    fn m2_pos(&mut self, x: f32, y: f32, z: f32) {
        self.ram.wf32(POS, x);
        self.ram.wf32(POS + 4, y);
        self.ram.wf32(POS + 8, z);
        self.ram.wf32(POS + 0xc, 1.0);
    }

    /// The spawn scale vector set to (sx, sy, 0, 1).
    fn m2_scale(&mut self, sx: f32, sy: f32) {
        self.ram.wf32(SCALE, sx);
        self.ram.wf32(SCALE + 4, sy);
        self.ram.w32(SCALE + 8, 0);
        self.ram.wf32(SCALE + 0xc, 1.0);
    }

    /// A sprite (0x1ae69c) from the record `rec` of the task's set isshiki/versus (+0x10) at priority 4, at the
    /// position vector `pos` with the scale vector 0x1f4080: the task.
    fn m2_sprite(&mut self, a0: u32, rec: u32, pos: u32) -> u32 {
        let set = self.ram.r32(a0 + 0x10);
        self.f_1ae69c(rec, set, 0, 4, pos, SCALE, 0)
    }

    /// The task's row block `i`.
    fn m2_row(&self, a0: u32, i: u32) -> u32 {
        self.ram.r32(a0.wrapping_add(0x28).wrapping_add(i.wrapping_mul(4)))
    }

    /// The word at `a` or-ed with `v`.
    fn m2_or(&mut self, a: u32, v: u32) {
        self.ram.w32(a, self.ram.r32(a) | v);
    }

    /// The word at `a` and-ed with `v`.
    fn m2_and(&mut self, a: u32, v: u32) {
        self.ram.w32(a, self.ram.r32(a) & v);
    }

    /// A row block's position (+0x10) and target (+0x20) set, w 1.
    fn m2_path(&mut self, rb: u32, from: (f32, f32, f32), to: (f32, f32, f32)) {
        self.ram.wf32(rb + 0x10, from.0);
        self.ram.wf32(rb + 0x14, from.1);
        self.ram.wf32(rb + 0x18, from.2);
        self.ram.wf32(rb + 0x1c, 1.0);
        self.ram.wf32(rb + 0x20, to.0);
        self.ram.wf32(rb + 0x24, to.1);
        self.ram.wf32(rb + 0x28, to.2);
        self.ram.wf32(rb + 0x2c, 1.0);
    }

    /// A row block's slide over `n` frames: its first sprite's counter (+0x40, +0x94) set to `n` and the step per
    /// frame (+0x30..) the distance from the position to the target divided by it.
    fn m2_slide(&mut self, rb: u32, n: u32) {
        self.ram.w32(self.ram.r32(rb + 0x40) + 0x94, n);
        for k in 0..3 {
            let d = self.ram.rf32(rb + 0x20 + 4 * k) - self.ram.rf32(rb + 0x10 + 4 * k);
            let c = self.ram.ri32(self.ram.r32(rb + 0x40) + 0x94) as f32;
            self.ram.wf32(rb + 0x30 + 4 * k, d / c);
        }
    }

    /// The row block's position (+0x10, xyz) copied into the sprites at its slots `slots` (their +0x50).
    fn m2_place(&mut self, rb: u32, slots: &[u32]) {
        for &o in slots {
            let s = self.ram.r32(rb + o);
            for k in 0..3 {
                self.ram.w32(s + 0x50 + 4 * k, self.ram.r32(rb + 0x10 + 4 * k));
            }
        }
    }

    /// The sprite at the row block's slot `o`: its x (+0x50) moved by `dx`, its y (+0x54) by `dy`.
    fn m2_nudge(&mut self, rb: u32, o: u32, dx: f32, dy: f32) {
        let s = self.ram.r32(rb + o);
        self.ram.wf32(s + 0x50, self.ram.rf32(s + 0x50) + dx);
        if dy != 0.0 {
            self.ram.wf32(s + 0x54, self.ram.rf32(s + 0x54) + dy);
        }
    }

    /// The row block's slide stepped: while its first sprite's counter (+0x40, +0x94) runs, the position (+0x10)
    /// moved by the step (+0x30, 0x17b0fc) and the counter counted down.
    fn m2_step(&mut self, rb: u32) {
        if self.ram.r32(self.ram.r32(rb + 0x40) + 0x94) != 0 {
            self.f_17b0fc(rb + 0x10, rb + 0x10, rb + 0x30);
            let s = self.ram.r32(rb + 0x40);
            self.ram.w32(s + 0x94, self.ram.r32(s + 0x94).wrapping_sub(1));
        }
    }

    /// 0x1b0338: the ranking screen's draw-state task (data a0, message a1: bit 1 state 0xf0, 1): state 0 made 1;
    /// 1 each frame the fog off (0x11320c), the blend form 5 (0x11176c), the alpha test (0x111e68: 0x11, 7), the
    /// PRIM bits (0x111738: 0, 1, 0) and the flush (0x11c2d8); 0xf0 / 0xf1 the task removed.
    pub(crate) fn f_1b0338(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 == 0 {
                return 0;
            }
            self.ram.w32(a0, 0xf0);
            return 1;
        }
        match self.ram.ri32(a0) {
            0 => {
                self.ram.w32(a0, self.ram.r32(a0).wrapping_add(1));
            }
            1 => {
                self.f_11320c(0);
                self.f_11176c(0, 5);
                self.f_111e68(0x11, 7, 0, 0);
                self.f_111738(0, 1, 0);
                self.f_11c2d8();
            }
            0xf0 | 0xf1 => {
                self.ram.w32(a0, 0xf1);
                self.f_1254ac(a0);
            }
            _ => {}
        }
        0
    }

    /// 0x1b0410: the ranking screen's task (data a0, see the file's notes; message a1, bit 1: state 0xf0, 1).
    /// State 0: at the start (+4 -1) the sets isshiki/versus and isshiki/message loaded (0x17298c), the 2D layer
    /// set (0x110f78: 2, 0x20) and the rows cleared; with the page kind 0 (the title's attract) a wait of 600
    /// frames first (0x20dfd8 counted, the blinking DEMONSTRATION 0x1b5430), else none. Then the draw-state task
    /// 0x1b0338 (priority 0x1d), the page (kind 1: 0, 2: 2, 0: the current one; 0x20d6ac keeps it) and its table
    /// (0x20dfd0), the twelve row blocks (0x123544 from 0x1f4e78, 0x70 bytes, their sprite slots cleared) and all
    /// the sprites made (the four background quarters, the cursor 0x20dfd4, every row's bars, portraits 0x1b3e10,
    /// rank / record / name texts and the champion's emblem 0x1b3fec, the two caption bars), all hidden; the
    /// countdown +0xc 1200 when the kind is not 0. State 1: the entrance stepped (0x1b1ab0), the rows laid out
    /// (0x1b2f7c: 11, 10, 0..9) and the countdown (when the step +8 is not 0) ends the screen at 0 (0xf0). State
    /// 0xf0: the page back to the saved one, the sprites ended (0x1b51e4, step not 0), the row blocks given back
    /// (0x123424), the page advanced (0..2, for the next time) and 0xf1: the 2D layer reset (0x111078), removed.
    pub(crate) fn f_1b0410(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 == 0 {
                return 0;
            }
            self.ram.w32(a0, 0xf0);
            return 1;
        }
        let state = self.ram.ri32(a0);
        match state {
            0 => {}
            1 => {
                self.f_1b1ab0(a0);
                for i in [0xb, 0xa, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9] {
                    self.f_1b2f7c(a0, i);
                }
                if self.ram.r32(a0 + 8) == 0 {
                    return 0;
                }
                let c = self.ram.r32(a0 + 0xc);
                if c == 0 {
                    return 0;
                }
                let c = c.wrapping_sub(1);
                self.ram.w32(a0 + 0xc, c);
                if c == 0 {
                    self.ram.w32(a0, 0xf0);
                }
                return 0;
            }
            0xf0 | 0xf1 => {
                if state == 0xf0 {
                    self.ram.w32(PAGE, self.ram.r32(PAGE_SAVED));
                    if self.ram.r32(a0 + 8) != 0 {
                        self.f_1b51e4(a0);
                    }
                    for i in 0..12 {
                        let b = self.m2_row(a0, i);
                        if b != 0 {
                            self.f_123424(POOL, b);
                        }
                    }
                    let p = self.ram.ri32(PAGE).wrapping_add(1);
                    self.ram.wi32(PAGE, if p < 3 { p } else { 0 });
                    self.ram.w32(a0, 0xf1);
                }
                self.f_111078();
                self.f_1254ac(a0);
                return 0;
            }
            _ => return 0,
        }

        // state 0: the wait, then the set up
        let timer = self.ram.ri32(a0 + 4);
        if timer == -1 {
            let s = self.f_17298c(0x0020_6748, 0x10);
            self.ram.w32(a0 + 0x10, s);
            let s = self.f_17298c(0x0020_6758, 0x10);
            self.ram.w32(a0 + 0x14, s);
            self.f_110f78(2, 0x20);
            for i in 0..12 {
                self.ram.w32(a0 + 0x28 + 4 * i, 0);
            }
            if self.ram.r32(a0 + 8) == 0 {
                self.ram.w32(a0 + 4, 600);
                self.ram.w32(BLINK, 0);
                return 0;
            }
            self.ram.w32(a0 + 4, 0);
        } else if timer != 0 {
            self.ram.w32(BLINK, self.ram.r32(BLINK).wrapping_add(1));
            self.f_1b5430();
            self.ram.w32(a0 + 4, self.ram.r32(a0 + 4).wrapping_sub(1));
            return 0;
        }

        let t = self.f_1248ac(0x1d, 0x001b_0338, 4);
        self.ram.w32(t, 0);
        self.ram.w32(PAGE_SAVED, self.ram.r32(PAGE));
        match self.ram.r32(a0 + 8) {
            1 => self.ram.w32(PAGE, 0),
            2 => self.ram.w32(PAGE, 2),
            _ => {}
        }
        match self.ram.ri32(PAGE) {
            0 => self.ram.w32(TABLE, 0x001f_5628),
            1 => self.ram.w32(TABLE, 0x001f_5740),
            2 => self.ram.w32(TABLE, 0x001f_5858),
            _ => {}
        }
        for i in 0..12 {
            let b = self.f_123544(POOL, 0x70);
            self.ram.w32(a0 + 0x28 + 4 * i, b);
            if b != 0 {
                for k in 0..5 {
                    self.ram.w32(b + 0x40 + 4 * k, 0);
                }
                for o in [0x54u32, 0x58, 0x5c, 0x60, 0x64] {
                    self.ram.w32(b + o, 0);
                }
            }
        }
        let rf = |m: &Self, a: u32| m.ram.rf32(a);

        // the background's four quarters and the cursor
        let z = rf(self, 0x0020_c2e8);
        for (x, y, slot) in [(320.0, 104.0, 0x18u32), (480.0, 104.0, 0x1c), (320.0, 344.0, 0x20), (480.0, 344.0, 0x24)] {
            self.m2_pos(x, y, z);
            self.m2_scale(1.0, 1.0);
            let t = self.m2_sprite(a0, 0x001f_7ff0, POS);
            self.ram.w32(a0 + slot, t);
        }
        self.m2_or(self.ram.r32(a0 + 0x1c) + 0x34, 0x20);
        self.m2_or(self.ram.r32(a0 + 0x20) + 0x34, 0x40);
        self.m2_or(self.ram.r32(a0 + 0x24) + 0x34, 0x60);
        self.m2_and(self.ram.r32(a0 + 0x18) + 4, 0xff7f_ffff);
        let t = self.m2_sprite(a0, 0x001f_8010, POS);
        self.ram.w32(0x0020_dfd4, t);
        self.m2_and(t + 4, 0xff7f_ffff);
        self.ram.w32(t + 0x78, 0);

        // rows 3..9: their bars
        let z = rf(self, 0x0020_c2ec);
        for i in 3..10 {
            let rb = self.m2_row(a0, i);
            self.m2_path(rb, (960.0, 48.0, z), (320.0, 48.0, z));
            self.m2_scale(2.5, 1.0);
            let t = self.m2_sprite(a0, 0x001f_8070, rb + 0x10);
            self.ram.w32(rb + 0x40, t);
            let t = self.m2_sprite(a0, 0x001f_8070, rb + 0x10);
            self.ram.w32(rb + 0x44, t);
            let s = self.ram.r32(rb + 0x40);
            self.m2_or(s + 0x34, 0x20);
            self.ram.w32(s + 0x94, 0);
            self.m2_or(s + 4, 1);
            self.m2_or(self.ram.r32(rb + 0x44) + 4, 1);
        }
        // rows 1 and 2: their bars
        let z = rf(self, 0x0020_c2f0);
        for i in 1..3 {
            let rb = self.m2_row(a0, i);
            if i == 1 {
                self.m2_path(rb, (960.0, 152.0, z), (320.0, 152.0, z));
            } else {
                self.m2_path(rb, (-320.0, 296.0, z), (320.0, 296.0, z));
            }
            self.m2_scale(4.0, 1.0);
            let t = self.m2_sprite(a0, 0x001f_80b0, rb + 0x10);
            self.ram.w32(rb + 0x40, t);
            self.m2_scale(1.0, 1.0);
            let t = self.m2_sprite(a0, 0x001f_8090, rb + 0x10);
            self.ram.w32(rb + 0x44, t);
            let t = self.m2_sprite(a0, 0x001f_80d0, rb + 0x10);
            self.ram.w32(rb + 0x48, t);
            let t = self.m2_sprite(a0, 0x001f_8070, rb + 0x10);
            self.ram.w32(rb + 0x4c, t);
            self.m2_scale(2.0, 1.0);
            let t = self.m2_sprite(a0, 0x001f_8070, rb + 0x10);
            self.ram.w32(rb + 0x50, t);
            self.m2_or(self.ram.r32(rb + 0x4c) + 0x34, 0x20);
            self.ram.w32(self.ram.r32(rb + 0x40) + 0x94, 0);
            for o in [0x40u32, 0x44, 0x48, 0x4c, 0x50] {
                self.m2_or(self.ram.r32(rb + o) + 4, 1);
            }
        }
        // row 0: its two bars, sliding in from both sides (their own paths +0x50 to +0xa0)
        self.m2_pos(-128.0, 128.0, 0.0);
        self.m2_scale(1.0, 1.0);
        let t = self.m2_sprite(a0, 0x001f_80f0, POS);
        let rb0 = self.m2_row(a0, 0);
        self.ram.w32(rb0 + 0x40, t);
        self.m2_pos(832.0, 320.0, 0.0);
        self.m2_scale(1.5, 1.0);
        let t = self.m2_sprite(a0, 0x001f_80f0, POS);
        let rb0 = self.m2_row(a0, 0);
        self.ram.w32(rb0 + 0x44, t);
        let (s40, s44) = (self.ram.r32(rb0 + 0x40), self.ram.r32(rb0 + 0x44));
        self.m2_or(s44 + 0x34, 0x20);
        self.ram.w32(s40 + 0x94, 0);
        self.ram.w32(s44 + 0x94, 0);
        self.m2_or(s40 + 4, 1);
        self.m2_or(s44 + 4, 1);
        let z = rf(self, 0x0020_c2f4);
        for (s, from, to) in [(s40, (-128.0f32, 128.0f32), (128.0f32, 128.0f32)), (s44, (832.0, 320.0), (448.0, 320.0))] {
            self.ram.wf32(s + 0x50, from.0);
            self.ram.wf32(s + 0x54, from.1);
            self.ram.wf32(s + 0x58, z);
            self.ram.wf32(s + 0x5c, 1.0);
            self.ram.wf32(s + 0xa0, to.0);
            self.ram.wf32(s + 0xa4, to.1);
            self.ram.wf32(s + 0xa8, z);
            self.ram.wf32(s + 0xac, 1.0);
        }
        self.m2_and(self.ram.r32(self.m2_row(a0, 3) + 0x40) + 4, 0xff7f_ffff);

        // rows 3..9: portrait, rank, name and record texts
        for i in 3..10 {
            let rb = self.m2_row(a0, i);
            self.m2_path(rb, (960.0, 48.0, z), (320.0, 48.0, z));
            self.m2_scale(0.5, 0.5);
            let t = self.f_1b3e10(a0, i);
            self.ram.w32(rb + 0x54, t);
            self.m2_scale(1.0, 1.0);
            let t = self.m2_sprite(a0, 0x001f_8110, rb + 0x10);
            self.ram.w32(rb + 0x58, t);
            let t = self.m2_sprite(a0, 0x001f_8110, rb + 0x10);
            self.ram.w32(rb + 0x60, t);
            if self.ram.r32(PAGE) == 2 {
                self.m2_scale(0.75, 1.0);
            }
            let t = self.m2_sprite(a0, 0x001f_8110, rb + 0x10);
            self.ram.w32(rb + 0x5c, t);
            for o in [0x54u32, 0x58, 0x5c, 0x60] {
                self.m2_or(self.ram.r32(rb + o) + 4, 1);
            }
        }
        // rows 1 and 2: the same, larger
        let z = rf(self, 0x0020_c2f8);
        for i in 1..3 {
            let rb = self.m2_row(a0, i);
            if i == 1 {
                self.m2_path(rb, (960.0, 152.0, z), (320.0, 152.0, z));
            } else {
                self.m2_path(rb, (-320.0, 296.0, z), (320.0, 296.0, z));
            }
            self.m2_scale(1.0, 1.0);
            let t = self.f_1b3e10(a0, i);
            self.ram.w32(rb + 0x54, t);
            self.m2_scale(1.25, 1.25);
            let t = self.m2_sprite(a0, 0x001f_8110, rb + 0x10);
            self.ram.w32(rb + 0x58, t);
            let t = self.m2_sprite(a0, 0x001f_8110, rb + 0x10);
            self.ram.w32(rb + 0x60, t);
            if self.ram.r32(PAGE) == 2 {
                self.m2_scale(1.0, 1.25);
            }
            let t = self.m2_sprite(a0, 0x001f_8110, rb + 0x10);
            self.ram.w32(rb + 0x5c, t);
            for o in [0x54u32, 0x58, 0x5c, 0x60] {
                self.m2_or(self.ram.r32(rb + o) + 4, 1);
            }
        }
        // row 0: the champion's texts, portrait and emblem
        let k = rf(self, 0x0020_c2fc);
        self.m2_pos(-128.0, 128.0, 0.0);
        self.m2_scale(1.75, k);
        let t = self.m2_sprite(a0, 0x001f_8110, POS);
        self.ram.w32(self.m2_row(a0, 0) + 0x58, t);
        self.m2_pos(832.0, 320.0, 0.0);
        self.m2_scale(k, k);
        let t = self.m2_sprite(a0, 0x001f_8110, POS);
        self.ram.w32(self.m2_row(a0, 0) + 0x60, t);
        if self.ram.r32(PAGE) == 2 {
            self.m2_scale(1.0, k);
        }
        let t = self.m2_sprite(a0, 0x001f_8110, POS);
        self.ram.w32(self.m2_row(a0, 0) + 0x5c, t);
        self.m2_pos(480.0, 160.0, 0.0);
        self.m2_scale(2.0, 2.0);
        let t = self.f_1b3e10(a0, 0);
        self.ram.w32(self.m2_row(a0, 0) + 0x54, t);
        self.m2_pos(160.0, 224.0, 0.0);
        self.m2_scale(0.0, 0.0);
        let t = self.f_1b3fec(a0, 0);
        let rb0 = self.m2_row(a0, 0);
        self.ram.w32(rb0 + 0x64, t);
        for o in [0x58u32, 0x5c, 0x60, 0x54, 0x64] {
            self.m2_or(self.ram.r32(rb0 + o) + 4, 1);
        }
        for o in [0x54u32, 0x64] {
            let s = self.ram.r32(rb0 + o);
            self.ram.w32(s + 0x94, 0);
            self.ram.w32(s + 0x78, 0x0080_8080);
        }

        // rows 10 and 11: the caption bars ("RANKING" and the mode), from the top and the bottom
        let z = rf(self, 0x0020_c300);
        let k1 = rf(self, 0x0020_c304);
        let rb = self.m2_row(a0, 10);
        self.m2_path(rb, (320.0, -32.0, z), (320.0, 32.0, z));
        for (sx, sy, rec, slot) in [
            (k1, 1.0, 0x001f_8010u32, 0x40u32),
            (1.0, 1.0, 0x001f_8030, 0x44),
            (rf(self, 0x0020_c308), 1.0, 0x001f_8050, 0x48),
            (0.75, 0.75, 0x001f_8110, 0x58),
            (0.5, 0.5, 0x001f_8110, 0x60),
        ] {
            self.m2_scale(sx, sy);
            let rb = self.m2_row(a0, 10);
            let t = self.m2_sprite(a0, rec, rb + 0x10);
            self.ram.w32(self.m2_row(a0, 10) + slot, t);
        }
        let s = self.ram.r32(self.m2_row(a0, 10) + 0x40);
        self.m2_and(s + 4, 0xff7f_ffff);
        self.ram.w32(s + 0x94, 0);
        let rb = self.m2_row(a0, 11);
        self.m2_path(rb, (320.0, 480.0, z), (320.0, 416.0, z));
        for (sx, sy, rec, slot) in [
            (k1, 1.0, 0x001f_8050u32, 0x40u32),
            (1.0, 1.0, 0x001f_8030, 0x44),
            (rf(self, 0x0020_c30c), 1.0, 0x001f_8010, 0x48),
            (0.75, 0.75, 0x001f_8110, 0x58),
            (0.5, 0.5, 0x001f_8110, 0x60),
        ] {
            self.m2_scale(sx, sy);
            let rb = self.m2_row(a0, 11);
            let t = self.m2_sprite(a0, rec, rb + 0x10);
            self.ram.w32(self.m2_row(a0, 11) + slot, t);
        }
        let rb = self.m2_row(a0, 11);
        self.ram.w32(self.ram.r32(rb + 0x40) + 0x94, 0);
        for o in [0x40u32, 0x44, 0x48] {
            self.m2_or(self.ram.r32(rb + o) + 0x34, 0x60);
        }

        self.ram.w32(a0, self.ram.r32(a0).wrapping_add(1));
        let c = if self.ram.r32(a0 + 8) == 0 { 0 } else { 0x4b0 };
        self.ram.w32(a0 + 0xc, c);
        0
    }

    /// 0x1b1ab0: the ranking screen's entrance, one step (+8) at a time with the timer +4: 0 the background
    /// faded in (its alpha +0xa0 by 8/3 a frame into the four quarters' colour alpha, 30 frames); 2 the caption
    /// bars slid in (30 frames) with "RANKING" and the page's mode ("ARCADE" / "VERSUS" / "SURVIVAL"); then rows 9
    /// down to 3 each slid in (30 frames) with its rank, name (the table's entry) and record (0x1b3c38) texts and
    /// shown (0x1b3bd0), and after 27 frames sent on to its place in the list (176, 480: 180 frames); 0x19 rows
    /// 1 and 2 slid in (15 frames) and shown (0x1b3ad0), the others hidden (0x1b3b68), then on 0x5a frames lower
    /// (+352); 0x1c the champion's bars slid in (30 frames) with its texts (0x1b39c0 shows them), rows 1 and 2
    /// hidden (0x1b3a38); 0x1d after 45 frames its portrait (48 frames) and emblem (32 frames) faded in. The
    /// waiting steps count the timer down, then go on.
    pub(crate) fn f_1b1ab0(&mut self, a0: u32) {
        let step = self.ram.r32(a0 + 8);
        let page = |m: &Self| m.ram.r32(PAGE);
        // a waiting step: the timer counted down, or the next step
        let wait = |m: &mut Self| {
            let t = m.ram.r32(a0 + 4);
            if t != 0 {
                m.ram.w32(a0 + 4, t.wrapping_sub(1));
                false
            } else {
                true
            }
        };
        // the rows 9..3 shown one after the other: (step, block slot, line, the table entry's offset, rank text)
        const SHOW: [(u32, u32, u32, u32, u32); 7] = [
            (4, 0x4c, 9, 0xfc, 0x0020_d6c8),
            (7, 0x48, 8, 0xe0, 0x0020_d6d0),
            (10, 0x44, 7, 0xc4, 0x0020_d6d8),
            (13, 0x40, 6, 0xa8, 0x0020_d6e0),
            (16, 0x3c, 5, 0x8c, 0x0020_d6e8),
            (19, 0x38, 4, 0x70, 0x0020_d6f0),
            (22, 0x34, 3, 0x54, 0x0020_d6f8),
        ];
        // their move to the list: (step, block slot, target depth, the timer after)
        const MOVE: [(u32, u32, u32, u32); 7] = [
            (5, 0x4c, 0x0020_c310, 0x15),
            (8, 0x48, 0x0020_c314, 0x15),
            (11, 0x44, 0x0020_c318, 0x15),
            (14, 0x40, 0x0020_c31c, 0x15),
            (17, 0x3c, 0x0020_c320, 0x15),
            (20, 0x38, 0x0020_c324, 0x15),
            (23, 0x34, 0x0020_c328, 0xa5),
        ];
        let next = match step {
            0 => {
                self.ram.w32(a0 + 4, 0x1e);
                self.ram.w32(a0 + 8, self.ram.r32(a0 + 8).wrapping_add(1));
                self.ram.w32(self.ram.r32(a0 + 0x18) + 0xa0, 0);
                return;
            }
            1 => {
                let s = self.ram.r32(a0 + 0x18);
                let d = self.f_1ea918(self.ram.rf32(s + 0xa0));
                let d = self.f_1e9490(d, self.ram.r64(0x0020_68d0));
                let f = self.f_1e9d20(d);
                self.ram.wf32(s + 0xa0, f);
                for o in [0x18u32, 0x1c, 0x20, 0x24] {
                    self.m2_and(self.ram.r32(a0 + o) + 0x78, 0x00ff_ffff);
                }
                for o in [0x18u32, 0x1c, 0x20, 0x24] {
                    let s = self.ram.r32(a0 + o);
                    let alpha = self.ram.rf32(self.ram.r32(a0 + 0x18) + 0xa0) as i32 as u32;
                    self.m2_or(s + 0x78, alpha << 24);
                }
                wait(self)
            }
            2 => {
                self.ram.w32(a0 + 4, 0x3c);
                self.m2_slide(self.ram.r32(a0 + 0x50), 0x1e);
                self.m2_slide(self.ram.r32(a0 + 0x54), 0x1e);
                self.ram.w32(self.ram.r32(self.ram.r32(a0 + 0x50) + 0x58) + 0x88, 0x0020_d6b0);
                self.ram.w32(self.ram.r32(self.ram.r32(a0 + 0x54) + 0x58) + 0x88, 0x0020_d6b0);
                let mode = match page(self) as i32 {
                    0 => Some(0x0020_d6b8),
                    1 => Some(0x0020_d6c0),
                    2 => Some(0x0020_6768),
                    _ => None,
                };
                if let Some(text) = mode {
                    self.ram.w32(self.ram.r32(self.ram.r32(a0 + 0x50) + 0x60) + 0x88, text);
                    self.ram.w32(self.ram.r32(self.ram.r32(a0 + 0x54) + 0x60) + 0x88, text);
                }
                true
            }
            3 | 6 | 9 | 12 | 15 | 18 | 21 | 24 | 27 => wait(self),
            4 | 7 | 10 | 13 | 16 | 19 | 22 => {
                let &(_, slot, line, off, rank) = SHOW.iter().find(|e| e.0 == step).unwrap();
                self.ram.w32(a0 + 4, 0x1b);
                self.m2_slide(self.ram.r32(a0 + slot), 0x1e);
                let rb = self.ram.r32(a0 + slot);
                self.ram.w32(self.ram.r32(rb + 0x58) + 0x88, rank);
                let rb = self.ram.r32(a0 + slot);
                self.ram.w32(self.ram.r32(rb + 0x60) + 0x88, self.ram.r32(TABLE).wrapping_add(off));
                let text = self.f_1b3c38(line, page(self));
                let rb = self.ram.r32(a0 + slot);
                self.ram.w32(self.ram.r32(rb + 0x5c) + 0x88, text);
                self.f_1b3bd0(self.ram.r32(a0 + slot));
                true
            }
            5 | 8 | 11 | 14 | 17 | 20 | 23 => {
                if !wait(self) {
                    return;
                }
                let &(_, slot, zaddr, timer) = MOVE.iter().find(|e| e.0 == step).unwrap();
                self.ram.w32(a0 + 4, timer);
                let rb = self.ram.r32(a0 + slot);
                self.ram.wf32(rb + 0x20, 176.0);
                self.ram.wf32(rb + 0x24, 480.0);
                self.ram.wf32(rb + 0x28, self.ram.rf32(zaddr));
                self.ram.wf32(rb + 0x2c, 1.0);
                self.m2_slide(rb, 0xb4);
                true
            }
            0x19 => {
                for o in [0x34u32, 0x38, 0x3c, 0x40, 0x44, 0x48, 0x4c] {
                    self.f_1b3b68(self.ram.r32(a0 + o));
                }
                self.ram.w32(a0 + 4, 0x69);
                for (slot, rank, off, line) in [(0x2cu32, 0x0020_d700u32, 0x1cu32, 1u32), (0x30, 0x0020_d708, 0x38, 2)] {
                    self.m2_slide(self.ram.r32(a0 + slot), 0xf);
                    let rb = self.ram.r32(a0 + slot);
                    self.ram.w32(self.ram.r32(rb + 0x58) + 0x88, rank);
                    let rb = self.ram.r32(a0 + slot);
                    self.ram.w32(self.ram.r32(rb + 0x60) + 0x88, self.ram.r32(TABLE).wrapping_add(off));
                    let text = self.f_1b3c38(line, page(self));
                    let rb = self.ram.r32(a0 + slot);
                    self.ram.w32(self.ram.r32(rb + 0x5c) + 0x88, text);
                }
                self.f_1b3ad0(self.ram.r32(a0 + 0x2c));
                self.f_1b3ad0(self.ram.r32(a0 + 0x30));
                true
            }
            0x1a => {
                if !wait(self) {
                    return;
                }
                self.ram.w32(a0 + 4, 0x5a);
                let z = self.ram.rf32(0x0020_c32c);
                for slot in [0x2cu32, 0x30] {
                    let rb = self.ram.r32(a0 + slot);
                    self.ram.wf32(rb + 0x20, 320.0);
                    let rb = self.ram.r32(a0 + slot);
                    self.ram.wf32(rb + 0x24, self.ram.rf32(rb + 0x24) + 352.0);
                    let rb = self.ram.r32(a0 + slot);
                    self.ram.wf32(rb + 0x28, z);
                    self.ram.wf32(rb + 0x2c, 1.0);
                    self.m2_slide(rb, 0x3c);
                }
                true
            }
            0x1c => {
                self.f_1b3a38(self.ram.r32(a0 + 0x2c));
                self.f_1b3a38(self.ram.r32(a0 + 0x30));
                self.ram.w32(a0 + 4, 0x2d);
                let rb0 = self.ram.r32(a0 + 0x28);
                self.ram.w32(self.ram.r32(rb0 + 0x40) + 0x94, 0x1e);
                self.ram.w32(self.ram.r32(rb0 + 0x44) + 0x94, 0x1e);
                for o in [0x40u32, 0x44] {
                    for k in 0..3 {
                        let rb0 = self.ram.r32(a0 + 0x28);
                        let s = self.ram.r32(rb0 + o);
                        let d = self.ram.rf32(s + 0xa0 + 4 * k) - self.ram.rf32(s + 0x50 + 4 * k);
                        let c = self.ram.ri32(self.ram.r32(rb0 + 0x40) + 0x94) as f32;
                        self.ram.wf32(s + 0xb0 + 4 * k, d / c);
                    }
                }
                let rb0 = self.ram.r32(a0 + 0x28);
                self.ram.w32(self.ram.r32(rb0 + 0x58) + 0x88, 0x0020_d710);
                self.ram.w32(self.ram.r32(rb0 + 0x60) + 0x88, self.ram.r32(TABLE));
                let text = self.f_1b3c38(0, page(self));
                let rb0 = self.ram.r32(a0 + 0x28);
                self.ram.w32(self.ram.r32(rb0 + 0x5c) + 0x88, text);
                self.f_1b39c0(self.ram.r32(a0 + 0x28));
                true
            }
            0x1d => {
                if !wait(self) {
                    return;
                }
                let rb0 = self.ram.r32(a0 + 0x28);
                self.ram.w32(self.ram.r32(rb0 + 0x54) + 0x94, 0x30);
                let e = self.ram.r32(rb0 + 0x64);
                self.ram.w32(e + 0x94, 0x20);
                self.ram.wf32(e + 0x60, 1.0);
                self.ram.wf32(e + 0x68, 1.0);
                true
            }
            _ => false,
        };
        if next {
            self.ram.w32(a0 + 8, self.ram.r32(a0 + 8).wrapping_add(1));
        }
    }

    /// 0x1b2f7c: the ranking screen's row a1 (0..11) laid out for this frame once the entrance (+8) has reached
    /// it: row 0 (step 0x1d) by 0x1b3310, rows 1 / 2 (0x1a) by 0x1b34d4, rows 3..9 (from 0x17 down to 5) by
    /// 0x1b3794, the caption bars 10 / 11 (step 3) here: their slide stepped and their pieces placed around the
    /// row's position (the bar's ends -176 / +176, the texts -288 / -160 for "RANKING", +40 / +168 for the mode,
    /// the second text 2 lower). No row block or a1 over 11: nothing.
    pub(crate) fn f_1b2f7c(&mut self, a0: u32, a1: u32) {
        let rb = self.m2_row(a0, a1);
        if rb == 0 || a1 >= 12 {
            return;
        }
        let step = self.ram.ri32(a0 + 8);
        match a1 {
            0 => {
                if step >= 0x1d {
                    self.f_1b3310(rb);
                }
            }
            1 | 2 => {
                if step >= 0x1a {
                    self.f_1b34d4(rb);
                }
            }
            3..=9 => {
                const FROM: [i32; 7] = [0x17, 0x14, 0x11, 0xe, 0xb, 8, 5];
                if step >= FROM[(a1 - 3) as usize] {
                    self.f_1b3794(rb);
                }
            }
            _ => {
                if step < 3 {
                    return;
                }
                self.m2_step(rb);
                self.m2_place(rb, &[0x40, 0x44, 0x48, 0x58, 0x60]);
                self.m2_nudge(rb, 0x40, -176.0, 0.0);
                self.m2_nudge(rb, 0x48, 176.0, 0.0);
                if a1 == 10 {
                    self.m2_nudge(rb, 0x58, -288.0, 0.0);
                    self.m2_nudge(rb, 0x60, -160.0, 0.0);
                } else {
                    self.m2_nudge(rb, 0x58, 40.0, 0.0);
                    self.m2_nudge(rb, 0x60, 168.0, 0.0);
                }
                let s = self.ram.r32(rb + 0x60);
                self.ram.wf32(s + 0x54, self.ram.rf32(s + 0x54) + 2.0);
            }
        }
    }

    /// 0x1b3310: the champion's row (block a0) laid out: its two bars slid along their own paths (+0x50 by +0xb0,
    /// counted by their +0x94), its portrait (+0x54) shrunk by 1/48 a frame while fading in (alpha +3), its emblem
    /// (+0x64) faded in (alpha +2); the rank text at the first bar (-96), the record text and the name at the
    /// second (-256, +64).
    pub(crate) fn f_1b3310(&mut self, a0: u32) {
        for o in [0x40u32, 0x44] {
            let s = self.ram.r32(a0 + o);
            if self.ram.r32(s + 0x94) != 0 {
                self.f_17b0fc(s + 0x50, s + 0x50, s + 0xb0);
                let s = self.ram.r32(a0 + o);
                self.ram.w32(s + 0x94, self.ram.r32(s + 0x94).wrapping_sub(1));
            }
        }
        let p = self.ram.r32(a0 + 0x54);
        if self.ram.r32(p + 0x94) != 0 {
            let f = self.ram.rf32(0x0020_c330);
            self.ram.wf32(p + 0x60, self.ram.rf32(p + 0x60) - f);
            let p = self.ram.r32(a0 + 0x54);
            self.ram.wf32(p + 0x68, self.ram.rf32(p + 0x68) - f);
            let p = self.ram.r32(a0 + 0x54);
            self.ram.w32(p + 0x78, self.ram.r32(p + 0x78).wrapping_add(0x0300_0000));
            let p = self.ram.r32(a0 + 0x54);
            self.ram.w32(p + 0x94, self.ram.r32(p + 0x94).wrapping_sub(1));
        }
        let e = self.ram.r32(a0 + 0x64);
        if self.ram.r32(e + 0x94) != 0 {
            self.ram.w32(e + 0x78, self.ram.r32(e + 0x78).wrapping_add(0x0200_0000));
            let e = self.ram.r32(a0 + 0x64);
            self.ram.w32(e + 0x94, self.ram.r32(e + 0x94).wrapping_sub(1));
        }
        for (dst, src) in [(0x58u32, 0x40u32), (0x5c, 0x44), (0x60, 0x44)] {
            let (d, s) = (self.ram.r32(a0 + dst), self.ram.r32(a0 + src));
            for k in 0..3 {
                self.ram.w32(d + 0x50 + 4 * k, self.ram.r32(s + 0x50 + 4 * k));
            }
        }
        self.m2_nudge(a0, 0x58, -96.0, 0.0);
        self.m2_nudge(a0, 0x5c, -256.0, 0.0);
        self.m2_nudge(a0, 0x60, 64.0, 0.0);
    }

    /// 0x1b34d4: row 1 or 2 (block a0) laid out: its slide stepped and its pieces placed around its position (the
    /// bar pieces -64 / -160 / +32 / -254, 24 up / +190, 24 down; the rank -296, 24 up; the portrait -64; the
    /// record text -64, 24 down; the name +224, 24 down), the portrait's colour 0x80808080.
    pub(crate) fn f_1b34d4(&mut self, a0: u32) {
        self.m2_step(a0);
        self.m2_place(a0, &[0x40, 0x44, 0x48, 0x4c, 0x50, 0x54, 0x58, 0x5c, 0x60]);
        self.m2_nudge(a0, 0x40, -64.0, 0.0);
        self.m2_nudge(a0, 0x44, -160.0, 0.0);
        self.m2_nudge(a0, 0x48, 32.0, 0.0);
        self.m2_nudge(a0, 0x4c, -254.0, -24.0);
        self.m2_nudge(a0, 0x50, 190.0, 24.0);
        self.m2_nudge(a0, 0x58, -296.0, -24.0);
        self.m2_nudge(a0, 0x54, -64.0, 0.0);
        self.m2_nudge(a0, 0x5c, -64.0, 24.0);
        self.m2_nudge(a0, 0x60, 224.0, 24.0);
        self.ram.w32(self.ram.r32(a0 + 0x54) + 0x78, 0x8080_8080);
    }

    /// 0x1b3794: a row 3..9 (block a0) laid out: its slide stepped and its pieces placed around its position (the
    /// bar's halves -160 / +160, the rank -224, the portrait -72, the record text at it, the name +232), the
    /// portrait's colour 0x80808080.
    pub(crate) fn f_1b3794(&mut self, a0: u32) {
        self.m2_step(a0);
        self.m2_place(a0, &[0x40, 0x44, 0x54, 0x58, 0x5c, 0x60]);
        self.m2_nudge(a0, 0x40, -160.0, 0.0);
        self.m2_nudge(a0, 0x44, 160.0, 0.0);
        self.m2_nudge(a0, 0x58, -224.0, 0.0);
        self.m2_nudge(a0, 0x54, -72.0, 0.0);
        self.m2_nudge(a0, 0x5c, 0.0, 0.0);
        self.m2_nudge(a0, 0x60, 232.0, 0.0);
        self.ram.w32(self.ram.r32(a0 + 0x54) + 0x78, 0x8080_8080);
    }

    /// 0x1b39c0: the champion's row (block a0) shown: the hide flag (bit 0 of +4) cleared on its bars (+0x40,
    /// +0x44), portrait, texts and emblem (+0x54..+0x64).
    pub(crate) fn f_1b39c0(&mut self, a0: u32) {
        for o in [0x40u32, 0x44, 0x54, 0x58, 0x5c, 0x60, 0x64] {
            self.m2_and(self.ram.r32(a0 + o) + 4, 0xffff_fffe);
        }
    }

    /// 0x1b3a38: row 1 or 2 (block a0) hidden: its sprites' (+0x40..+0x60) flags or-ed with 0xfffffffe (as the
    /// program has it: every flag but the hide bit set).
    pub(crate) fn f_1b3a38(&mut self, a0: u32) {
        for o in [0x40u32, 0x44, 0x48, 0x4c, 0x50, 0x54, 0x58, 0x5c, 0x60] {
            self.m2_or(self.ram.r32(a0 + o) + 4, 0xffff_fffe);
        }
    }

    /// 0x1b3ad0: row 1 or 2 (block a0) shown: the hide flag (bit 0 of +4) cleared on its sprites (+0x40..+0x60).
    pub(crate) fn f_1b3ad0(&mut self, a0: u32) {
        for o in [0x40u32, 0x44, 0x48, 0x4c, 0x50, 0x54, 0x58, 0x5c, 0x60] {
            self.m2_and(self.ram.r32(a0 + o) + 4, 0xffff_fffe);
        }
    }

    /// 0x1b3b68: a row 3..9 (block a0) hidden as 0x1b3a38: its sprites (+0x40, +0x44, +0x54..+0x60) flags or-ed
    /// with 0xfffffffe.
    pub(crate) fn f_1b3b68(&mut self, a0: u32) {
        for o in [0x40u32, 0x44, 0x54, 0x58, 0x5c, 0x60] {
            self.m2_or(self.ram.r32(a0 + o) + 4, 0xffff_fffe);
        }
    }

    /// 0x1b3bd0: a row 3..9 (block a0) shown: the hide flag cleared on its sprites (+0x40, +0x44, +0x54..+0x60).
    pub(crate) fn f_1b3bd0(&mut self, a0: u32) {
        for o in [0x40u32, 0x44, 0x54, 0x58, 0x5c, 0x60] {
            self.m2_and(self.ram.r32(a0 + o) + 4, 0xffff_fffe);
        }
    }

    /// 0x1b3e10: the portrait of the table entry a1's character (+0x18, 1..14: the records 0x1f8130..0x1f82d0) as
    /// a sprite (0x1ae69c, a0's set isshiki/versus, priority 4, at the spawn vectors 0x1f4070), its image window
    /// (+0x38 / +0x3c u, v and +0x40 / +0x44 the size) by the row: 0 the whole (0, 0, 0x100), 1 / 2 the
    /// character's from 0x1f8380 (0x90 x 0x50), 3..9 from 0x1f8310 (0xc0 x 0x40). The task. (Another character:
    /// no sprite; the program then writes the window to its a2 register's leftover, taken as 0 here.)
    pub(crate) fn f_1b3e10(&mut self, a0: u32, a1: u32) -> u32 {
        let e = self.ram.r32(TABLE).wrapping_add(a1.wrapping_mul(0x1c));
        let ch = self.ram.r16(e + 0x18) as i16 as i32;
        const RECS: [u32; 14] = [
            0x001f_8150,
            0x001f_8210,
            0x001f_81d0,
            0x001f_8250,
            0x001f_81f0,
            0x001f_8170,
            0x001f_8190,
            0x001f_8290,
            0x001f_81b0,
            0x001f_8270,
            0x001f_8230,
            0x001f_8130,
            0x001f_82b0,
            0x001f_82d0,
        ];
        let i = ch.wrapping_sub(1) as u32;
        let mut t = 0;
        if i < 14 {
            let set = self.ram.r32(a0 + 0x10);
            t = self.f_1ae69c(RECS[i as usize], set, 0, 4, POS, SCALE, 0);
        }
        let win = (ch.wrapping_sub(1) as u32).wrapping_mul(8);
        match a1 {
            0 => {
                self.ram.w32(t + 0x38, 0);
                self.ram.w32(t + 0x3c, 0);
                self.ram.w32(t + 0x40, 0x100);
                self.ram.w32(t + 0x44, 0x100);
            }
            1 | 2 => {
                self.ram.w32(t + 0x38, self.ram.r32(win.wrapping_add(0x001f_8380)));
                self.ram.w32(t + 0x3c, self.ram.r32(win.wrapping_add(0x001f_8384)));
                self.ram.w32(t + 0x40, 0x90);
                self.ram.w32(t + 0x44, 0x50);
            }
            3..=9 => {
                self.ram.w32(t + 0x38, self.ram.r32(win.wrapping_add(0x001f_8310)));
                self.ram.w32(t + 0x3c, self.ram.r32(win.wrapping_add(0x001f_8314)));
                self.ram.w32(t + 0x40, 0xc0);
                self.ram.w32(t + 0x44, 0x40);
            }
            _ => {}
        }
        t
    }

    /// 0x1b3fec: the champion's emblem: a sprite from the record 0x1f82f0 of a0's set isshiki/message (+0x14,
    /// priority 4, at the spawn vectors 0x1f4070), its image the table entry a1's character + 3 (+0x14, its image
    /// record +0x10 from the set's list +0x2c). The task.
    pub(crate) fn f_1b3fec(&mut self, a0: u32, a1: u32) -> u32 {
        let e = self.ram.r32(TABLE).wrapping_add(a1.wrapping_mul(0x1c));
        let ch = self.ram.r16(e + 0x18) as i16 as i32;
        let set = self.ram.r32(a0 + 0x14);
        let t = self.f_1ae69c(0x001f_82f0, set, 0, 4, POS, SCALE, 0);
        let img = ch.wrapping_add(3) as u32;
        self.ram.w32(t + 0x14, img);
        let list = self.ram.r32(self.ram.r32(t + 0xc) + 0x2c);
        self.ram.w32(t + 0x10, img.wrapping_mul(0x24).wrapping_add(list));
        t
    }

    /// 0x1b51e4: the ranking screen's sprites ended (state 0xf0): the background's four, every row's bars, the
    /// champion's bars, the rows' portraits and texts, the champion's emblem and the caption bars' pieces.
    pub(crate) fn f_1b51e4(&mut self, a0: u32) {
        for o in [0x18u32, 0x1c, 0x20, 0x24] {
            self.ram.w32(self.ram.r32(a0 + o), 0xf0);
        }
        let end = |m: &mut Self, i: u32, slots: &[u32]| {
            for &o in slots {
                let rb = m.m2_row(a0, i);
                m.ram.w32(m.ram.r32(rb + o), 0xf0);
            }
        };
        for i in 3..10 {
            end(self, i, &[0x40, 0x44]);
        }
        for i in 1..3 {
            end(self, i, &[0x40, 0x44, 0x48, 0x4c, 0x50]);
        }
        end(self, 0, &[0x40, 0x44]);
        for i in 3..10 {
            end(self, i, &[0x54, 0x58, 0x5c, 0x60]);
        }
        for i in 1..3 {
            end(self, i, &[0x54, 0x58, 0x5c, 0x60]);
        }
        end(self, 0, &[0x54, 0x58, 0x5c, 0x60, 0x64]);
        end(self, 10, &[0x40, 0x44, 0x48, 0x58, 0x60]);
        end(self, 11, &[0x40, 0x44, 0x48, 0x58, 0x60]);
    }

    /// 0x1b5430: the ranking screen's wait (the title's attract): every 16 frames out of 32 (0x20dfd8 & 0x30) the
    /// caption "DEMONSTRATION" (0x206838) printed by the 2D text layer (0x1110fc 1, colour 0x80808080, the cursor
    /// 0x1f4c14 at the layer's origin + (0xec, 0x15e), scale 1) and flushed (0x11c2d8).
    pub(crate) fn f_1b5430(&mut self) {
        if self.ram.r32(BLINK) & 0x30 == 0 {
            return;
        }
        self.f_1110fc(1);
        self.ram.w32(0x001f_3f38, 0xffff_ffff);
        self.ram.w32(0x001f_3f54, 0x8080_8080);
        self.ram.w16(0x001f_4c14, self.ram.r16(0x001f_41b8).wrapping_add(0xec));
        self.ram.w16(0x001f_4c16, self.ram.r16(0x001f_41ba).wrapping_add(0x15e));
        self.ram.wf32(0x001f_3f3c, 1.0);
        self.ram.wf32(0x001f_3f40, 1.0);
        self.f_1112f0(0x0020_6838);
        self.f_11c2d8();
    }
}
