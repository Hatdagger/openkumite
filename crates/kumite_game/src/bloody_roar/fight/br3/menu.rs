//! The PS2 game's menus (engine addition): a menu is a task over a grid of items, each item a sprite with its
//! animations (still, highlighted, chosen), a cursor the pads move and a choice that sends the owning script's thread
//! to the item's code; and the pads as the game reads them each frame (`pads_update`).
//!
//! State: in the RAM (the menu tasks, the pad block)
//!
//! A menu (0x134 bytes): +0 state, +4 flags, +8 the script's VM context, +0xc the thread to send, +0x10 the items'
//! texture set, +0x14 their layer, +0x18 the start delay, +0x1c its countdown, +0x20 columns, +0x24 rows, +0x28 the
//! items (6 words each: sprite record, start, still, highlighted, chosen, the choice's code; code offsets), +0x2c the
//! cancel's code, +0x30 / +0x34 the cursor's column and row, +0xd8 the choose buttons, +0xdc the cancel buttons, +0xe0
//! the silent items (a bit per item), +0xe4 the item sprites (20; -1 where an item has no record).
//!
//! Flags: 1 / 0x40 / 0x80 columns move by the d-pad (left / right; also up / down; down / right forward), 2 rows by it, 0x10 / 0x20 the cursor
//! wraps (columns / rows), 0x100 / 0x200 pads 1 / 2 count, 0x400 the choice tells the game's tasks, 0x800 quiet,
//! 0x10000 the items to show again, 0x20000 start, 0x40000 chosen (the menu restarts), 0x80000 end, 0x100000 frozen.
//!
//! Pads (`PADS`, 0x40 bytes a port): +0 connected (≥ 0), +8 the last frame's buttons, +0xa held, +0xc pressed,
//! +0xe released, +0x10 pressed or repeating (after 16 frames, every 2), +0x12 the repeat's countdown; the merged
//! masks of all ports at `PADS_ALL` (held, pressed, released, repeat). Buttons: L2 1, R2 2, L1 4, R1 8, triangle
//! 0x10, circle 0x20, cross 0x40, square 0x80, select 0x100, L3 0x200, R3 0x400, start 0x800, up 0x1000, right
//! 0x2000, down 0x4000, left 0x8000.

use super::sprite::UPDATE_SPRITE;
use super::task;
use super::Machine;

/// The update function the game stores for a menu.
pub const UPDATE_MENU: u32 = 0x001a_b138;
const PADS: u32 = super::ram_map::PADS;
const PADS_ALL: u32 = 0x001f_4d3a;

/// A pad's buttons (the game's bits).
pub mod button {
    pub const L2: u16 = 1;
    pub const R2: u16 = 2;
    pub const L1: u16 = 4;
    pub const R1: u16 = 8;
    pub const TRIANGLE: u16 = 0x10;
    pub const CIRCLE: u16 = 0x20;
    pub const CROSS: u16 = 0x40;
    pub const SQUARE: u16 = 0x80;
    pub const SELECT: u16 = 0x100;
    pub const START: u16 = 0x800;
    pub const UP: u16 = 0x1000;
    pub const RIGHT: u16 = 0x2000;
    pub const DOWN: u16 = 0x4000;
    pub const LEFT: u16 = 0x8000;
}

/// A scripted pad (a debug hook: `OKB_BR3PAD`): "frame:BUTTON+BUTTON,…", each entry the buttons held from that
/// frame on (none: released), e.g. "300:START,306:,400:DOWN,404:".
pub fn pad_script(text: &str) -> Vec<(u64, u16)> {
    let mut out: Vec<(u64, u16)> = text
        .split(',')
        .filter_map(|e| {
            let (f, b) = e.split_once(':')?;
            let mut bits = 0u16;
            for name in b.split('+').filter(|n| !n.is_empty()) {
                bits |= match name.trim().to_ascii_uppercase().as_str() {
                    "L2" => button::L2,
                    "R2" => button::R2,
                    "L1" => button::L1,
                    "R1" => button::R1,
                    "TRIANGLE" => button::TRIANGLE,
                    "CIRCLE" => button::CIRCLE,
                    "CROSS" => button::CROSS,
                    "SQUARE" => button::SQUARE,
                    "SELECT" => button::SELECT,
                    "START" => button::START,
                    "UP" => button::UP,
                    "RIGHT" => button::RIGHT,
                    "DOWN" => button::DOWN,
                    "LEFT" => button::LEFT,
                    _ => 0,
                };
            }
            Some((f.trim().parse().ok()?, bits))
        })
        .collect();
    out.sort_by_key(|e| e.0);
    out
}

/// The buttons a pad script holds at `frame`.
pub fn pad_script_at(script: &[(u64, u16)], frame: u64) -> u16 {
    script.iter().rev().find(|e| e.0 <= frame).map_or(0, |e| e.1)
}

impl Machine {
    /// The pads' frame (the game reads them after each frame): `held` per port (None: not connected).
    pub fn pads_update(&mut self, held: [Option<u16>; 4]) {
        let mut all = [0u16; 4];
        for (k, h) in held.iter().enumerate() {
            let p = PADS + 0x40 * k as u32;
            let Some(now) = *h else {
                self.ram.w16(p, 0xffff);
                continue;
            };
            self.ram.w16(p, 0);
            let old = self.ram.r16(p + 0xa);
            self.ram.w16(p + 8, old);
            self.ram.w16(p + 0xa, now);
            let changed = now ^ old;
            let pressed = now & changed;
            self.ram.w16(p + 0xc, pressed);
            self.ram.w16(p + 0x10, pressed);
            self.ram.w16(p + 0xe, old & changed);
            if now == 0 || now != old {
                self.ram.w16(p + 0x12, 0x10);
            } else {
                let t = self.ram.r16(p + 0x12) as i16 - 1;
                self.ram.w16(p + 0x12, t as u16);
                if t == 0 {
                    self.ram.w16(p + 0x10, now);
                    self.ram.w16(p + 0x12, 2);
                }
            }
            for (i, o) in [0xa, 0xc, 0xe, 0x10].iter().enumerate() {
                all[i] |= self.ram.r16(p + o);
            }
        }
        for (i, v) in all.iter().enumerate() {
            self.ram.w16(PADS_ALL + 2 * i as u32, *v);
        }
    }

    /// A menu from the record at `rec` (code offsets inside it): its texture set `set`, layer `layer`, for the thread
    /// `regs` of the script `ctx`.
    pub fn menu_create(&mut self, ctx: u32, regs: u32, rec: u32, set: u32, layer: u32) -> u32 {
        let m = task::create(&mut self.ram, 0, UPDATE_MENU, 0x134);
        if m == 0 {
            return 0;
        }
        let r = |mm: &Self, k: u32| mm.ram.r32(rec + 4 * k);
        self.ram.w32(m, 0);
        self.ram.w32(m + 8, ctx);
        self.ram.w32(m + 0xc, regs);
        self.ram.w32(m + 0x10, set);
        self.ram.w32(m + 4, r(self, 0));
        self.ram.w32(m + 0x20, r(self, 1));
        self.ram.w32(m + 0x24, r(self, 2));
        self.ram.w32(m + 0x28, rec + 0x20);
        self.ram.w32(m + 0x2c, rec + 0xc);
        self.ram.w32(m + 0x18, r(self, 4));
        self.ram.w32(m + 0xd8, r(self, 5));
        self.ram.w32(m + 0xdc, r(self, 6));
        self.ram.w32(m + 0xe0, r(self, 7));
        self.ram.w32(m + 0x34, 0);
        self.ram.w32(m + 0x30, 0);
        self.ram.w32(m + 0x14, layer);
        for o in (0x38..0x38 + 0x50).step_by(4).chain((0x88..0x88 + 0x50).step_by(4)).chain((0xe4..0xe4 + 0x50).step_by(4)) {
            self.ram.w32(m + o, 0);
        }
        m
    }

    fn menu_base(&self, m: u32) -> u32 {
        let ctx = self.ram.r32(m + 8);
        self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c)
    }

    fn menu_items(&self, m: u32) -> i32 {
        self.ram.ri32(m + 0x20) * self.ram.ri32(m + 0x24)
    }

    /// Restarts sprite `s`'s animation at the code offset `anim` (run at once).
    pub fn sprite_restart(&mut self, s: u32, anim: u32) {
        self.ram.w32(s + 4, self.ram.r32(s + 4) & !0x40_0000);
        self.ram.w32(s + 0x1c, anim);
        self.ram.w32(s + 0x18, anim);
        for o in [0x20u32, 0x24, 0x28, 0x2c, 0x30, 0x64, 0x6c, 0x74] {
            self.ram.w32(s + o, 0);
        }
        self.sprite_animate(s);
    }

    /// A menu task's frame (`msg` 0); `msg` & 1: told to end.
    pub fn update_menu_task(&mut self, m: u32, msg: u32) -> bool {
        if msg != 0 {
            if msg & 1 != 0 {
                self.ram.w32(m, 0xf0);
                return true;
            }
            return false;
        }
        let flags = self.ram.r32(m + 4);
        match self.ram.r32(m) {
            0 => {
                self.ram.w32(m + 4, flags & !0xc0000);
                if flags & 0x20000 != 0 {
                    self.menu_start(m);
                    self.ram.w32(m, 1);
                }
            }
            1 => {
                if flags & 0x40000 != 0 {
                    self.ram.w32(m, 0);
                    self.ram.w32(m + 4, flags & !0x20000);
                } else if flags & 0x80000 != 0 {
                    self.ram.w32(m, 0xf0);
                    self.ram.w32(m + 4, flags & !0x20000);
                } else if flags & 0x100000 == 0 && self.ram.r32(super::ram_map::SYSTEM_VARIABLES[0xb]) == 0 {
                    self.menu_step(m);
                }
            }
            0xf0 | 0xf1 => {
                if self.ram.r32(m) == 0xf0 {
                    self.menu_finish(m);
                    self.ram.w32(m, 0xf1);
                }
                task::remove(&mut self.ram, m);
            }
            _ => {}
        }
        false
    }

    /// The menu's items made (where not made yet) and started.
    fn menu_start(&mut self, m: u32) {
        self.ram.w32(m + 4, self.ram.r32(m + 4) | 0x10000);
        self.ram.w32(m + 0x1c, self.ram.r32(m + 0x18));
        let base = self.menu_base(m);
        let mut item = self.ram.r32(m + 0x28);
        for i in 0..self.menu_items(m).max(0) as u32 {
            let slot = m + 0xe4 + 4 * i;
            if self.ram.r32(slot) == 0 {
                if self.ram.r32(item) == 0 {
                    self.ram.w32(slot, u32::MAX);
                } else {
                    let layer = self.ram.ri32(m + 0x14);
                    let s = task::create(&mut self.ram, layer + 0x19, UPDATE_SPRITE, 0x120);
                    let def = self.ram.r32(item).wrapping_add(base);
                    let set = self.ram.r32(m + 0x10);
                    let r = |mm: &Self, k: u32| mm.ram.r32(def + 4 * k);
                    self.ram.w32(s, 0);
                    self.ram.w32(s + 4, r(self, 0));
                    self.ram.w32(s + 8, self.ram.r32(m + 8));
                    self.ram.w32(s + 0x34, 0);
                    self.ram.w32(s + 0xc, set);
                    let table = self.ram.r32(set + super::texsets::R_TABLE);
                    self.ram.w32(s + 0x10, r(self, 1).wrapping_mul(0x24).wrapping_add(table));
                    self.ram.w32(s + 0x14, r(self, 1));
                    for (o, k) in [(0x38u32, 2u32), (0x3c, 3), (0x40, 4), (0x44, 5)] {
                        self.ram.w32(s + o, r(self, k));
                    }
                    self.ram.wf32(s + 0x60, 1.0);
                    self.ram.wf32(s + 0x68, 1.0);
                    self.ram.w32(s + 0x70, 0);
                    self.ram.w32(s + 0x78, r(self, 6));
                    for o in [0x20u32, 0x24, 0x28, 0x2c, 0x30, 0x88, 0x90, 0x98] {
                        self.ram.w32(s + o, 0);
                    }
                    self.ram.w32(slot, s);
                }
            }
            let s = self.ram.r32(slot);
            if s != u32::MAX {
                let anim = self.ram.r32(item + 4).wrapping_add(base);
                self.sprite_restart(s, anim);
            }
            item += 0x18;
        }
    }

    /// The items' sprites told to end.
    fn menu_finish(&mut self, m: u32) {
        let mut item = self.ram.r32(m + 0x28);
        for i in 0..self.menu_items(m).max(0) as u32 {
            let slot = m + 0xe4 + 4 * i;
            let s = self.ram.r32(slot);
            if s != 0 && s != u32::MAX && self.ram.r32(item) != 0 {
                self.ram.w32(s, 0xf0);
            }
            self.ram.w32(slot, 0);
            item += 0x18;
        }
    }

    /// Every item's sprite restarted at the animation at word `field` of its record.
    fn menu_items_to(&mut self, m: u32, field: u32) {
        let base = self.menu_base(m);
        let mut item = self.ram.r32(m + 0x28);
        for i in 0..self.menu_items(m).max(0) as u32 {
            let s = self.ram.r32(m + 0xe4 + 4 * i);
            if s != 0 && s != u32::MAX {
                let anim = self.ram.r32(item + 4 * field).wrapping_add(base);
                self.sprite_restart(s, anim);
            }
            item += 0x18;
        }
    }

    /// Item `i`'s sprite restarted at the animation at word `field` of its record.
    fn menu_item_to(&mut self, m: u32, i: i32, field: u32) {
        let s = self.ram.r32(m + 0xe4 + 4 * i as u32);
        if s == 0 || s == u32::MAX {
            return;
        }
        let rec = self.ram.r32(m + 0x28) + 0x18 * i as u32;
        let anim = self.ram.r32(rec + 4 * field).wrapping_add(self.menu_base(m));
        self.sprite_restart(s, anim);
    }

    fn slot_of(&self, m: u32, col: i32, row: i32) -> u32 {
        self.ram.r32(m + 0xe4 + 4 * (row * self.ram.ri32(m + 0x20) + col) as u32)
    }

    /// A menu's frame (module header).
    fn menu_step(&mut self, m: u32) {
        if self.ram.r32(m + 0x1c) != 0 {
            self.ram.w32(m + 0x1c, self.ram.r32(m + 0x1c) - 1);
            return;
        }
        let (cols, rows) = (self.ram.ri32(m + 0x20), self.ram.ri32(m + 0x24));
        let (mut col, mut row) = (self.ram.ri32(m + 0x30), self.ram.ri32(m + 0x34));
        let cur = cols * row + col;
        let base = self.menu_base(m);
        let regs = self.ram.r32(m + 0xc);
        for pad in 0..4u32 {
            let flags = self.ram.r32(m + 4);
            if (pad == 0 && flags & 0x100 == 0) || (pad == 1 && flags & 0x200 == 0) {
                continue;
            }
            let pressed = self.ram.r16(PADS + 0x40 * pad + 0xc);
            let repeat = self.ram.r16(PADS + 0x40 * pad + 0x10);
            if self.ram.r16(m + 0xd8) & pressed != 0 && flags & 0x10000 == 0 {
                // chosen: the thread to the item's code
                let rec = cur as u32 * 0x18 + self.ram.r32(m + 0x28);
                let code = self.ram.r32(rec + 0x14);
                if code != 0 {
                    self.ram.w32(m + 4, flags | 0x40000);
                    self.ram.w32(regs + 0x58, code.wrapping_add(base));
                    if flags & 0x400 != 0 {
                        self.tasks_message(0x40000);
                    }
                    self.menu_items_to(m, 2);
                    self.ram.wi32(regs + 0x4c, cur);
                    if (self.ram.r32(m + 0xe0) >> cur) & 1 == 0 && flags & 0x800 == 0 {
                        self.play_sound(0x300, 9);
                    }
                    return;
                }
            } else if self.ram.r16(m + 0xdc) & pressed != 0 {
                if flags & 0x10000 == 0 {
                    let code = self.ram.r32(self.ram.r32(m + 0x2c));
                    if code != 0 {
                        self.ram.w32(m + 4, flags | 0x40000);
                        self.ram.w32(regs + 0x58, code.wrapping_add(base));
                        if flags & 0x400 != 0 {
                            self.tasks_message(0x20000);
                        }
                        self.menu_items_to(m, 2);
                        self.play_sound(0x300, 6);
                        return;
                    }
                }
                continue;
            } else {
                let mut moved = false;
                if flags & 1 != 0 {
                    if repeat & button::RIGHT != 0 {
                        col += 1;
                        moved = true;
                    } else if repeat & button::LEFT != 0 {
                        col -= 1;
                        moved = true;
                    }
                }
                if flags & 0x40 != 0 && !moved {
                    if repeat & (button::RIGHT | button::UP) != 0 {
                        col += 1;
                        moved = true;
                    } else if repeat & (button::LEFT | button::DOWN) != 0 {
                        col -= 1;
                        moved = true;
                    }
                }
                if flags & 2 != 0 && !moved {
                    if repeat & button::DOWN != 0 {
                        row += 1;
                        moved = true;
                    } else if repeat & button::UP != 0 {
                        row -= 1;
                        moved = true;
                    }
                }
                if flags & 0x80 != 0 && !moved {
                    if repeat & (button::DOWN | button::RIGHT) != 0 {
                        col += 1;
                    } else if repeat & (button::UP | button::LEFT) != 0 {
                        col -= 1;
                    }
                }
            }
        }
        let flags = self.ram.r32(m + 4);
        col = if flags & 0x10 == 0 {
            col.clamp(0, (cols - 1).max(0))
        } else if col >= cols {
            0
        } else if col < 0 {
            cols - 1
        } else {
            col
        };
        row = if flags & 0x20 == 0 {
            row.clamp(0, (rows - 1).max(0))
        } else if row >= rows {
            0
        } else if row < 0 {
            rows - 1
        } else {
            row
        };
        if self.slot_of(m, col, row) == u32::MAX {
            // an empty item: skip past it in the repeat's direction (when the cursor wraps), else stay
            let all_repeat = self.ram.r16(PADS_ALL + 6);
            let (old_col, old_row) = (self.ram.ri32(m + 0x30), self.ram.ri32(m + 0x34));
            if flags & 0x10 == 0 || col == old_col {
                col = old_col;
            } else if all_repeat & button::RIGHT != 0 {
                while self.slot_of(m, col, row) == u32::MAX {
                    col = if col + 1 >= cols { 0 } else { col + 1 };
                }
            } else if all_repeat & button::LEFT != 0 {
                while self.slot_of(m, col, row) == u32::MAX {
                    col = if col - 1 < 0 { cols - 1 } else { col - 1 };
                }
            }
            if flags & 0x20 == 0 || row == old_row {
                row = old_row;
            } else if all_repeat & button::DOWN != 0 {
                while self.slot_of(m, col, row) == u32::MAX {
                    row = if row + 1 >= rows { 0 } else { row + 1 };
                }
            } else if all_repeat & button::UP != 0 {
                while self.slot_of(m, col, row) == u32::MAX {
                    row = if row - 1 < 0 { rows - 1 } else { row - 1 };
                }
            }
        }
        let show = flags & 0x10000 != 0;
        if col != self.ram.ri32(m + 0x30) || show {
            self.menu_item_to(m, cur, 4);
            let to = cols * self.ram.ri32(m + 0x34) + col;
            self.ram.wi32(m + 0x30, col);
            self.menu_item_to(m, to, 3);
            if !show {
                self.play_sound(0x300, if flags & 0x800 != 0 { 0 } else { 0xb });
            }
        }
        // (the item the frame started on, as the game restarts it)
        if row != self.ram.ri32(m + 0x34) || show {
            self.menu_item_to(m, cur, 4);
            let to = row * cols + self.ram.ri32(m + 0x30);
            self.ram.wi32(m + 0x34, row);
            self.menu_item_to(m, to, 3);
            if !show {
                self.play_sound(0x300, if flags & 0x800 != 0 { 0 } else { 10 });
            }
        }
        self.ram.w32(m + 4, self.ram.r32(m + 4) & !0x10000);
        let _ = base;
    }

    /// A sound request as the program makes it (0x1c5128 with the word 0x7f00 and no delay): `kind` 0x300 an
    /// effect (`n`: the bank slot << 8 | the number), 0x100 the music.
    pub fn play_sound(&mut self, kind: u32, n: u32) {
        self.f_1c5128(kind, n);
    }
}
