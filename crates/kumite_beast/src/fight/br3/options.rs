//! The PS2 game's options screens written in its program rather than its scripts (engine addition): each a task the
//! title's script starts and waits on (op 20.0a), ported.
//!
//! State: in the RAM (the tasks' data, the players' button layouts at `PAD_CONFIG`)
//!
//! The controller configuration (task 0x1ac000): both players' eight buttons and the action each sends, changed with
//! left / right while the button is held, SELECT for the defaults, START to leave (task word 1: 1 when changed).

use super::Machine;
use super::ram_map::PADS;

/// The controller configuration task's update (the game's address, `Machine::update`).
pub const UPDATE_PAD_CONFIG: u32 = 0x001a_c000;

/// The players' button layouts (4 × 8 action codes), their defaults (two tables of 8 by the vibration-capable pad
/// word 0x1f430e), the screen's working copies (2 × 8 indexes into `ACTION_CODES`, then the copies it started with).
const PAD_CONFIG: u32 = 0x001f_5c48;
const PAD_CONFIG_DEFAULTS: u32 = 0x001f_6180;
const PAD_KIND: u32 = 0x001f_430e;
const WORKING: u32 = 0x0021_06c0;
const STARTED: u32 = 0x0021_06e0;
/// The buttons' pad bits (8), their names, the actions' names (14) and codes, the players' columns.
const BUTTON_BITS: u32 = 0x001f_7650;
const BUTTON_NAMES: u32 = 0x001f_7630;
const ACTION_NAMES: u32 = 0x001f_7660;
const ACTION_CODES: u32 = 0x001f_7698;
const COLUMNS: u32 = 0x0020_d6a0;
/// The screen's texts (the program's strings).
const TITLE: u32 = 0x0020_6450;
const PLAYER_N: u32 = 0x0020_6468;
const MARKS: u32 = 0x0020_6478;
const HELP: u32 = 0x0020_6488;
/// A place for a formatted string above the pool.
const SCRATCH: u32 = 0x01ed_fd00;

impl Machine {
    /// The players' button layouts set to the defaults (0x13deb0, the boot's).
    pub fn pad_config_defaults(&mut self) {
        let table = if self.ram.r8(PAD_KIND) == 0 { 2 } else { 1 };
        for k in 0..4u32 {
            for j in 0..8u32 {
                let v = self.ram.r16(PAD_CONFIG_DEFAULTS + table * 0x10 + 2 * j);
                self.ram.w16(PAD_CONFIG + k * 0x10 + 2 * j, v);
            }
        }
    }

    /// Player `p`'s layout as indexes into the actions (into `WORKING`, and `STARTED` too when `both`).
    fn pad_config_load(&mut self, p: u32, both: bool) {
        let none = self.ram.r16(ACTION_CODES);
        for j in 0..8u32 {
            let code = self.ram.r16(PAD_CONFIG + p * 0x10 + 2 * j);
            let mut i = 0u32;
            if code != none {
                i = 1;
                while i < 0xd && self.ram.r16(ACTION_CODES + 2 * i) != code {
                    i += 1;
                }
            }
            self.ram.w16(WORKING + p * 0x10 + 2 * j, i as u16);
            if both {
                self.ram.w16(STARTED + p * 0x10 + 2 * j, i as u16);
            }
        }
    }

    /// A text of the screen in the UI font (24 pixels) at (x, y), scaled, in `colour`.
    fn config_text(&mut self, text: u32, x: i32, y: i32, scale: f32, colour: u32) {
        let z = self.ram.rf32(super::ops::TEXT_DEPTH);
        self.draw_text(1, [x as f32, y as f32, z], [scale, scale], colour, text);
    }

    /// The controller configuration's frame (0x1ac000).
    pub fn update_pad_config(&mut self, t: u32, msg: u32) -> bool {
        if msg != 0 {
            return false;
        }
        match self.ram.r32(t) {
            0 => {
                let parent = self.ram.r32(t + 8);
                if parent != 0 {
                    self.ram.w8(parent + 2, 0xf8);
                }
                for p in 0..2 {
                    self.pad_config_load(p, true);
                }
                self.ram.w32(t, 1);
                self.ram.w32(t + 4, 0);
            }
            1 => {
                if self.ram.r32(t + 8) != 0 {
                    // the screen dimmed behind
                    self.prim_scaled_uv(0, 0x6c0 + 0x140, 0x720 + 0xe0, 0xff_ffff, 0x280, 0x1c0, [0, 0, 0, 0x66], 0, [0, 0, 0x280, 0x1c0]);
                }
                self.config_text(TITLE, 0x40, 0x20, 0.75, 0x8040_8020);
                let pressed = self.ram.r16(PADS + 0xc);
                if pressed & 0x800 == 0 {
                    for p in 0..2u32 {
                        let x = self.ram.ri32(COLUMNS + 4 * p);
                        let label = self.ram.cstr(PLAYER_N).replace("%d", &(p + 1).to_string());
                        self.ram.fill(SCRATCH, 0, 32);
                        self.ram.write(SCRATCH, label.as_bytes());
                        self.config_text(SCRATCH, x, 0x50, 0.75, 0x8080_8080);
                        let held = self.ram.r16(PADS + 0x40 * p + 0xa);
                        let mut sel: i32 = 8;
                        if held & 0x100 == 0 {
                            for j in 0..8u32 {
                                if held & self.ram.r16(BUTTON_BITS + 2 * j) != 0 {
                                    let at = WORKING + p * 0x10 + 2 * j;
                                    let v = self.pad_config_step(self.ram.r16(at) as i16 as i32, 0xd, p);
                                    self.ram.w16(at, v as u16);
                                    sel = j as i32;
                                    break;
                                }
                            }
                        } else {
                            self.pad_config_defaults();
                            self.pad_config_load(p, false);
                            sel = -1;
                        }
                        for j in 0..8u32 {
                            let y = 0x80 + 0x18 * j as i32;
                            let colour = if j as i32 == sel {
                                self.config_text(MARKS, x + 0x2e, y, 0.75, 0x8040_8080);
                                0x8040_8080
                            } else {
                                0x8080_8080
                            };
                            let name = self.ram.r32(BUTTON_NAMES + 4 * j);
                            self.config_text(name, x, y, 0.75, 0x8080_8080);
                            let action = self.ram.r16(WORKING + p * 0x10 + 2 * j) as u32;
                            let name = self.ram.r32(ACTION_NAMES + 4 * action.min(13));
                            self.config_text(name, x + 0x40, y, 0.75, colour);
                        }
                    }
                    self.config_text(HELP, 0xbc, 0x180, 0.5, 0x8080_8080);
                } else {
                    self.play_sound(0x300, 9);
                    self.ram.w32(t, 0xf0);
                    self.pad_config_changed(t);
                }
            }
            0xf0 => {
                self.pad_config_changed(t);
                let codes = ACTION_CODES;
                for p in 0..2u32 {
                    for j in 0..8u32 {
                        let i = self.ram.r16(WORKING + p * 0x10 + 2 * j) as u32;
                        let code = self.ram.r16(codes + 2 * i.min(13));
                        self.ram.w16(PAD_CONFIG + p * 0x10 + 2 * j, code);
                    }
                }
                self.ram.w32(t, 0xf1);
            }
            0xf1 => {
                let parent = self.ram.r32(t + 8);
                if parent != 0 {
                    self.ram.w8(parent + 2, 0xf9);
                }
                super::task::remove(&mut self.ram, t);
            }
            _ => {}
        }
        false
    }

    /// Task word 1 set when a layout differs from the one the screen started with.
    fn pad_config_changed(&mut self, t: u32) {
        for p in 0..2u32 {
            for j in 0..8u32 {
                let o = p * 0x10 + 2 * j;
                if self.ram.r16(WORKING + o) != self.ram.r16(STARTED + o) {
                    self.ram.w32(t + 4, 1);
                }
            }
        }
    }

    /// An action index stepped by pad `p`'s left / right press over 0..=n (0x1abf8c: left from 0 to n, right from n
    /// to 0).
    fn pad_config_step(&self, v: i32, n: i32, p: u32) -> i32 {
        let pressed = self.ram.r16(PADS + 0x40 * p + 0xc);
        if pressed & 0x8000 != 0 {
            if v < 1 { n } else { v - 1 }
        } else if pressed & 0x2000 != 0 {
            if n <= v { 0 } else { v + 1 }
        } else {
            v
        }
    }
}

/// The easy settings' task (0x1b881c): its mode 3 is the CPU battle mode's settings (both computer fighters, their
/// costumes, the stage), drawn and run by the program's list menu (0x124138 / 0x12416c).
pub const UPDATE_EASY_SETTINGS: u32 = 0x001b_881c;

/// The list menu's record (0x210f80): +2 its state, +3 frozen, +5 horizontal, +6 items, +7 the cursor (1..), +8 its
/// handler; the CPU battle's fields: +0x28 the cursor mark shown, +0x2c / +0x30 its blink counters, +0x34 the set,
/// +0x38 / +0x3c the fighters (indexes into `ORDER`), +0x3a / +0x3e their costumes, +0x40 the stage (0 random).
const LIST: u32 = 0x0021_0f80;
/// The characters in the menus' order, the characters' full names (0x20 each), the costumes' and stages' names,
/// the stage kept between visits, the screen's texts and scales.
const ORDER: u32 = 0x001f_8a78;
const FULL_NAMES: u32 = 0x001f_8a88;
const COSTUME_NAMES: u32 = 0x001f_8c68;
const STAGE_NAMES: u32 = 0x001f_8c88;
const KEPT_STAGE: u32 = 0x0020_d770;
const T_MARK: u32 = 0x0020_d778;
const T_COSTUME: u32 = 0x0020_d788;
const T_START: u32 = 0x0020_d790;
const T_EXIT: u32 = 0x0020_d798;
const T_COM1: u32 = 0x0020_d7a0;
const T_COM2: u32 = 0x0020_d7a8;
const T_CHARACTER_SELECT: u32 = 0x0020_6f18;
const T_STAGE_SELECT: u32 = 0x0020_6f30;
const T_STAGE_N: u32 = 0x0020_6f60;
const T_STAGE_RANDOM: u32 = 0x0020_6f70;
const NAME_SCALES: [u32; 2] = [0x0020_c390, 0x0020_c394];
const ITEM_SCALE: u32 = 0x0020_c398;
/// The merged pads (held +0xa, pressed +0xc, repeat +0x10), the unlocks' word (the hidden characters).
const PADS_ALL: u32 = 0x001f_4d30;
const UNLOCKS: u32 = 0x001f_4bd4;

impl Machine {
    /// The characters the menus offer (0x1babf8): 12, and one more for each hidden character opened.
    fn offered_characters(&self) -> i32 {
        let u = self.ram.r32(UNLOCKS);
        let n = if u & 1 != 0 { 0xd } else { 0xc };
        if u & 2 != 0 { n + 1 } else { n }
    }

    /// A character's index in the menus' order (0x1bada8; 1 when absent).
    fn menu_index(&self, ch: u16) -> u16 {
        (0..0xf).find(|&i| self.ram.r8(ORDER + i) as u16 == ch).map_or(1, |i| i as u16)
    }

    /// The list menu's cursor moved by the merged pads' repeat (0x124284; nothing while another button is held).
    fn list_cursor(&mut self) {
        if self.ram.r16(PADS_ALL + 0xa) & 0xfff != 0 {
            return;
        }
        let repeat = self.ram.r16(PADS_ALL + 0x10);
        let (next, prev) = if self.ram.r8(LIST + 5) == 0 { (0x4000, 0x1000) } else { (0x2000, 0x8000) };
        let (n, cur) = (self.ram.r8(LIST + 6), self.ram.r8(LIST + 7));
        if repeat & next != 0 {
            self.play_sound(0x300, 10);
            self.ram.w8(LIST + 7, if cur < n { cur + 1 } else { 1 });
        }
        if repeat & prev != 0 {
            let cur = self.ram.r8(LIST + 7);
            self.play_sound(0x300, 10);
            self.ram.w8(LIST + 7, if cur == 1 { n } else { cur - 1 });
        }
    }

    /// A halfword field stepped by left / right over lo..=hi, wrapping (0x12442c with the repeat).
    fn list_step(&mut self, at: u32, lo: i16, hi: i16) {
        let mut v = self.ram.r16(at) as i16;
        v = v.clamp(lo, hi.max(lo));
        if self.ram.r16(PADS_ALL + 0xa) & 0x9ff == 0 {
            let repeat = self.ram.r16(PADS_ALL + 0x10);
            if repeat == 0x2000 {
                self.play_sound(0x300, 0xb);
                v = if v + 1 > hi { lo } else { v + 1 };
            }
            if repeat == 0x8000 {
                self.play_sound(0x300, 0xb);
                v = if v - 1 < lo { hi } else { v - 1 };
            }
        }
        self.ram.w16(at, v as u16);
    }

    /// A text of the CPU battle screen (24-pixel font).
    fn list_text(&mut self, text: u32, x: i32, y: i32, scale: f32, colour: u32) {
        let z = self.ram.rf32(super::ops::TEXT_DEPTH);
        self.draw_text(1, [x as f32, y as f32, z], [scale, scale], colour, text);
    }

    /// The screen's top-left box of `w` × `h` texels of the set's image `image` at (u, v), drawn at screen (x, y).
    #[allow(clippy::too_many_arguments)]
    fn list_picture(&mut self, image: u32, uvwh: [i32; 4], x: i32, y: i32, size: [i32; 2], z: u32, colour: u32) {
        let set = self.ram.r32(LIST + 0x34);
        let tex = self.ram.r32(set + super::texsets::R_TABLE) + 0x24 * image;
        let sx = self.ram.r16(0x001f_41b8) as i16 as i32;
        let sy = self.ram.r16(0x001f_41ba) as i16 as i32;
        self.prim_scaled_uv(0, sx + x + size[0] / 2, sy + y + size[1] / 2, z, size[0], size[1], colour.to_le_bytes(), tex, uvwh);
    }

    /// The row of the offered characters' faces (0x1bac20), the chosen one larger.
    fn list_faces(&mut self, y: i32, count: i32, chosen: i32) {
        for i in 0..count {
            let big = i == chosen - 1;
            let (off, size, z, colour) = if big { (-4, 0x20, 0xff_ffff, 0x8080_8080) } else { (0, 0x18, 0xff_fffe, 0x2080_8080) };
            let k = self.ram.r8(ORDER + i as u32 + 1) as i32 - 1;
            let (u, v) = (k.rem_euclid(4) * 0x20, k.div_euclid(4) * 0x20);
            self.list_picture(0, [u, v, 0x20, 0x20], i * 0x18 + 0xd8 + off, y + off, [size, size], z, colour);
        }
    }

    /// The CPU battle screen's handler (0x1ba42c): `item` k = the cursor's item to step, 0x100 the background,
    /// 0x100 + k item k drawn, 0x1ff the end.
    fn cpu_battle_item(&mut self, item: u32) {
        let cur = self.ram.r8(LIST + 7) as u32;
        let colour = if item == cur + 0x100 { 0x8020_80ff } else { 0x8070_7070 };
        let mark = item == cur + 0x100 && self.ram.r32(LIST + 0x28) != 0;
        let n = self.offered_characters() as i16;
        let half = 0.5;
        match item {
            1 => self.list_step(LIST + 0x38, 1, n),
            2 => self.list_step(LIST + 0x3a, 0, 2),
            3 => self.list_step(LIST + 0x3c, 1, n),
            4 => self.list_step(LIST + 0x3e, 0, 2),
            5 => self.list_step(LIST + 0x40, 0, 9),
            0x100 => {
                let sx = self.ram.r16(0x001f_41b8) as i16 as i32;
                let sy = self.ram.r16(0x001f_41ba) as i16 as i32;
                self.prim_scaled_uv(0, sx + 0x38 + 0x108, sy + 0x30 + 0xb0, 0xff_fffe, 0x210, 0x160, [0, 0, 0, 0x40], 0, [0, 0, 0x210, 0x160]);
                self.list_text(T_CHARACTER_SELECT, 0x58, 0x50, 0.75, 0x8080_8080);
                self.list_text(T_STAGE_SELECT, 0x58, 0x118, 0.75, 0x8080_8080);
            }
            0x101 | 0x103 => {
                let (y, name_y, faces_y, field, label, k) =
                    if item == 0x101 { (0x70, 0x8a, 100, 0x38, T_COM1, 0) } else { (0xc0, 0xda, 0xb4, 0x3c, T_COM2, 1) };
                if mark {
                    self.list_text(T_MARK, 0x56, y, 0.75, colour);
                }
                self.list_text(label, 0x68, y, half, colour);
                let idx = self.ram.r16(LIST + field) as u32;
                let s = self.ram.rf32(NAME_SCALES[k]);
                self.list_text(FULL_NAMES + idx * 0x20, 0xe2, name_y, s, colour);
                self.list_faces(faces_y, n as i32, idx as i32);
            }
            0x102 | 0x104 => {
                let (y, field) = if item == 0x102 { (0xa0, 0x3a) } else { (0xf0, 0x3e) };
                if mark {
                    self.list_text(T_MARK, 0x56, y, 0.75, colour);
                }
                self.list_text(T_COSTUME, 0x68, y, half, colour);
                let c = self.ram.r16(LIST + field) as u32;
                self.list_text(COSTUME_NAMES + c * 10, 0xb0, y, half, colour);
            }
            0x105 => {
                if mark {
                    self.list_text(T_MARK, 0x56, 0x138, 0.75, colour);
                }
                let st = self.ram.r16(LIST + 0x40) as i16;
                let name = self.ram.cstr(STAGE_NAMES + st as u32 * 0x20);
                let text = if st == 0 {
                    self.ram.cstr(T_STAGE_RANDOM).replace("%s", &name)
                } else {
                    self.ram.cstr(T_STAGE_N).replacen("%d", &st.to_string(), 1).replace("%s", &name)
                };
                self.ram.fill(SCRATCH, 0, 64);
                self.ram.write(SCRATCH, &text.as_bytes()[..text.len().min(63)]);
                self.list_text(SCRATCH, 0x68, 0x138, half, colour);
                let (u, v) = ((st as i32 / 5) << 7, (st as i32 % 5) * 0x30);
                self.list_picture(1, [u, v, 0x82, 0x32], 0xf8, 0x150, [0x82, 0x32], 0xff_ffff, 0x8060_6060);
            }
            0x106 | 0x107 => {
                let (y, text) = if item == 0x106 { (0x160, T_START) } else { (0x178, T_EXIT) };
                if mark {
                    self.list_text(T_MARK, 0x56, y, 0.75, colour);
                }
                let s = self.ram.rf32(ITEM_SCALE);
                self.list_text(text, 0x68, y, s, colour);
            }
            _ => {}
        }
        // the cursor's mark blinks: shown 30 frames, hidden 15
        if item == cur + 0x100 {
            let (on, off) = (self.ram.ri32(LIST + 0x2c), self.ram.ri32(LIST + 0x30));
            if on != 0 {
                self.ram.wi32(LIST + 0x2c, on - 1);
                self.ram.w32(LIST + 0x28, 1);
            } else if off != 0 {
                self.ram.wi32(LIST + 0x30, off - 1);
                self.ram.w32(LIST + 0x28, 0);
            } else {
                self.ram.wi32(LIST + 0x2c, 0x1e);
                self.ram.wi32(LIST + 0x30, 0xf);
            }
        }
    }

    /// The list menu's frame (0x12416c): the cursor and the current item's step, then every item drawn.
    fn list_frame(&mut self) {
        if self.ram.r8(LIST + 2) == 0 {
            self.ram.w8(LIST + 2, 1);
        }
        if self.ram.r8(LIST + 3) == 0 {
            self.list_cursor();
            let cur = self.ram.r8(LIST + 7) as u32;
            self.cpu_battle_item(cur);
        }
        self.cpu_battle_item(0x100);
        for k in 1..=self.ram.r8(LIST + 6) as u32 {
            self.cpu_battle_item(0x100 + k);
        }
        self.cpu_battle_item(0x1ff);
    }

    /// The easy settings' task's frame (0x1b881c; its mode 3, the CPU battle). Its word 2 on leaving: 0 started, 1
    /// left by EXIT.
    pub fn update_easy_settings(&mut self, t: u32, msg: u32) -> bool {
        if msg != 0 {
            if msg & 1 != 0 {
                self.ram.w32(t, 0xf0);
                return true;
            }
            return false;
        }
        match self.ram.r32(t) {
            0 => {
                let set = self.texset_load("isshiki/easysel", 0x10);
                self.ram.w32(t + 0xc, set);
                self.ram.w32(LIST + 0x34, set);
                // the list menu (0x124138): 7 items, the cursor on the first
                self.ram.fill(LIST, 0, 0x34);
                self.ram.w8(LIST + 6, 7);
                self.ram.w8(LIST + 7, 1);
                self.ram.w32(LIST + 8, 0x001b_a42c);
                self.ram.w16(LIST + 0x10, 0xffff);
                self.ram.w8(LIST + 4, 0xff);
                let i1 = self.menu_index(self.ram.r16(0x001f_539e));
                let i2 = self.menu_index(self.ram.r16(0x001f_53f6));
                self.ram.w16(LIST + 0x38, i1);
                self.ram.w16(LIST + 0x3a, self.ram.r16(0x001f_53a0));
                self.ram.w16(LIST + 0x3c, i2);
                self.ram.w16(LIST + 0x3e, self.ram.r16(0x001f_53f8));
                self.ram.w16(LIST + 0x40, self.ram.r32(KEPT_STAGE) as u16);
                self.ram.w32(LIST + 0x2c, 0x1e);
                self.ram.w32(LIST + 0x30, 0xf);
                self.ram.w32(t, 1);
            }
            1 => {
                self.list_frame();
                if self.ram.r16(PADS_ALL + 0xc) & 0x840 != 0 {
                    match self.ram.r8(LIST + 7) {
                        6 => {
                            self.ram.w32(t, 0xf0);
                            self.ram.w32(t + 8, 0);
                        }
                        7 => {
                            self.ram.w32(t, 0xf0);
                            self.ram.w32(t + 8, 1);
                        }
                        _ => {}
                    }
                }
            }
            0xf0 => {
                self.play_sound(0x300, 9);
                if self.ram.r8(LIST + 7) == 6 {
                    // the CPU battle chosen (0x1b8ba4, mode 3): the fighters, their costumes and the stage set, the
                    // game's watch mode next
                    let c1 = self.ram.r8(ORDER + self.ram.r16(LIST + 0x38) as u32) as u16;
                    let c2 = self.ram.r8(ORDER + self.ram.r16(LIST + 0x3c) as u32) as u16;
                    self.ram.w16(0x001f_539e, c1);
                    self.ram.w16(0x001f_53a0, self.ram.r16(LIST + 0x3a));
                    self.ram.w16(0x001f_53f6, c2);
                    self.ram.w16(0x001f_53f8, self.ram.r16(LIST + 0x3e));
                    let st = self.ram.r16(LIST + 0x40);
                    let stage = if st == 0 { (((self.rand() & 0x7fff) >> 12) + 1) as u16 } else { st };
                    self.ram.w16(0x001f_52b8, stage);
                    self.watch = Some(super::title::FightChoice {
                        fighters: [(c1 as u32, self.ram.r16(LIST + 0x3a) as u8), (c2 as u32, self.ram.r16(LIST + 0x3e) as u8)],
                        stage: stage as u32,
                    });
                }
                self.ram.w32(KEPT_STAGE, self.ram.r16(LIST + 0x40) as u32);
                self.ram.w32(t, 0xf1);
                super::task::remove(&mut self.ram, t);
            }
            0xf1 => super::task::remove(&mut self.ram, t),
            _ => {}
        }
        false
    }
}
