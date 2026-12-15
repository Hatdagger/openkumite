//! The PS2 game's script instructions beyond the VM core (engine addition): pointers (op 08), texture sets (op 0f),
//! the screen (op 18), globals (op 20), the work array (op 22). Each is the game's handler rewritten; what the port
//! does not run yet falls back to `vm`'s skip.
//!
//! State: in the RAM

use super::heap;
use super::vm::{T_R19, T_RESULT, T_SP};
use super::Machine;

/// The work array scripts keep numbers in (op 22.04): its address, 0 when none.
const WORK_ARRAY: u32 = 0x0020_cde8;
/// The display's screen offset (x, y halves), the system font's place and scale.
const SCREEN_OFFSET: u32 = 0x001f_41b8;
const SYSTEM_FONT_AT: u32 = 0x001f_4c14;
const SYSTEM_FONT_SCALE: u32 = 0x001f_3f3c;
/// The fighters' words (the fight's objects, 4 slots).
const FIGHTERS: u32 = 0x001f_54f8;
/// The pads' vibration switch (the program's small data), a place for a formatted number above the pool.
const VIBRATION_ON: u32 = 0x0020_c474;
const NUMBER_SCRATCH: u32 = 0x01ed_fe00;
/// A word the menus keep (20.14), the play data's characters' use counts (0x58 apart by character) and its
/// changed flag, the text colours (by digit after character 8).
const MENU_WORD: u32 = 0x0020_cdec;
const PLAY_DATA_USES: u32 = 0x001f_5970;
const PLAY_DATA_CHANGED: u32 = 0x001f_5598;
const TEXT_COLOURS: u32 = 0x001f_7b68;
/// The play data's unlock words (4), the two hidden characters' "opened this game" flags, the extra modes' word.
const UNLOCKS: u32 = 0x001f_4bd0;
const HIDDEN_FIRST: u32 = 0x001f_5518;
const HIDDEN_SECOND: u32 = 0x001f_551c;
const EXTRA_MODES: u32 = 0x0020_d5f4;
/// The depth the scripts' text is drawn at (a float of the program's small data).
pub(super) const TEXT_DEPTH: u32 = 0x0020_c2c8;
/// The pointer op 20.11 sets (a table the menus read).
const MENU_TABLE: u32 = 0x0020_d5f0;
/// The texture-memory cursor (`texsets`).
const TEX_CURSOR: u32 = 0x0020_d2f8;
/// The vector comparison's epsilon (op 0a.08).
const VECTOR_EPSILON: u32 = 0x0020_c0a4;
/// op 07.07's two epsilons (above, below)
const FLOAT_EPSILON: u32 = 0x0020_c09c;

/// The game's direction of (`y`, `x`) as an int angle (0x10000 a turn): its atan2 (0x120c5c), each octant from its
/// table of atan over [0, 1] in 2048 steps (0x120be4).
pub(super) fn game_atan2(y: f32, x: f32) -> i32 {
    let t = |r: f32| {
        let i = (r * 2048.0 + 0.5) as i32;
        ((i as f64 / 2048.0).atan() * 65536.0 / std::f64::consts::TAU).round() as i32
    };
    if 0.0 <= y {
        if 0.0 <= x {
            if x <= y {
                if y == 0.0 {
                    0
                } else {
                    0x4000 - t(x / y)
                }
            } else {
                t(y / x)
            }
        } else if -x <= y {
            0x4000 + t(-x / y)
        } else {
            0x8000 - t(y / -x)
        }
    } else if 0.0 <= x {
        if x <= -y {
            t(x / -y) - 0x4000
        } else {
            -t(-y / x)
        }
    } else if -x <= -y {
        -0x4000 - t(-x / -y)
    } else {
        t(-y / -x) - 0x8000
    }
}
/// The PRIM bits of the 2D primitives (`sprite`).
pub(super) const PRIM_BITS: u32 = 0x001f_4e10;

impl Machine {
    pub(super) fn set_result(&mut self, regs: u32, v: u32) {
        self.ram.w32(regs + T_R19, v);
        self.ram.w32(regs + T_RESULT, v);
    }

    pub(super) fn top(&self, regs: u32) -> u32 {
        self.ram.r32(self.ram.r32(regs + T_SP))
    }

    pub(super) fn drop_top(&mut self, regs: u32) {
        self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
    }

    /// Runs the instruction if this file ports it: Some(next instruction).
    pub(super) fn exec_more(&mut self, ctx: u32, regs: u32, ip: u32, op: u8, sub: u8) -> Option<u32> {
        match op {
            0x08 => self.op_pointer(ctx, regs, ip, sub),
            0x05 => self.op_byte(ctx, regs, ip, sub),
            0x06 => self.op_short(ctx, regs, ip, sub),
            0x07 => self.op_float(ctx, regs, ip, sub),
            0x0a => self.op_vector(ctx, regs, ip, sub),
            0x0f => self.op_texset(ctx, regs, ip, sub),
            0x18 => match self.op_screen(ctx, regs, ip, sub) {
                None => self.op_screen_more(ctx, regs, ip, sub),
                r => r,
            },
            0x20 => self.op_global(ctx, regs, ip, sub),
            0x23 => self.op_flow_event(ctx, regs, ip, sub),
            0x24 => self.op_player(ctx, regs, ip, sub),
            0x16 => match self.op_gs(ctx, regs, ip, sub) {
                None => self.op_gs_more(ctx, regs, ip, sub),
                r => r,
            },
            0x12 => self.op_collide(ctx, regs, ip, sub),
            0x14 => self.op_14(ctx, regs, ip, sub),
            0x1a => self.op_effect(ctx, regs, ip, sub),
            0x25 => self.op_25(ctx, regs, ip, sub),
            0x27 => self.op_27(ctx, regs, ip, sub),
            0x28 => self.op_28(ctx, regs, ip, sub),
            0x29 => self.op_29(ctx, regs, ip, sub),
            0x2b => self.op_2b(ctx, regs, ip, sub),
            0x1f => self.op_sprite(ctx, regs, ip, sub),
            0x11 => self.op_motion(ctx, regs, ip, sub),
            0x10 => self.op_model(ctx, regs, ip, sub),
            0x19 => self.op_camera(ctx, regs, ip, sub),
            0x26 => match self.op_fighter(ctx, regs, ip, sub) {
                None => self.op_fighter_more(ctx, regs, ip, sub),
                r => r,
            },
            0x0e => self.op_files(ctx, regs, ip, sub),
            0x22 => self.op_work(ctx, regs, ip, sub),
            0x2c => self.op_ai(ctx, regs, ip, sub),
            0x09 | 0x0b | 0x0c | 0x0d | 0x13 | 0x15 | 0x17 | 0x1b | 0x1c | 0x1d | 0x1e | 0x21 | 0x2a => self.op_more(ctx, regs, ip, op, sub),
            _ => None,
        }
    }

    // ---- op 08: pointers, indirect jumps and calls

    fn op_pointer(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
        let result = self.ram.ri32(regs + T_RESULT);
        Some(match sub {
            1 | 4 | 5 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (self.ram.r32(a), self.ram.r32(b));
                let v = match sub {
                    1 => y,
                    4 => x.wrapping_add(y),
                    _ => x.wrapping_sub(y),
                };
                self.ram.w32(a, v);
                self.ram.w32(regs + T_RESULT, v);
                next
            }
            2 | 3 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                if sub == 2 {
                    self.drop_top(regs);
                } else {
                    self.ram.w32(a, self.ram.r32(a).wrapping_sub(4));
                }
                self.ram.w32(regs + T_RESULT, self.ram.r32(a));
                next
            }
            6 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.ram.w32(regs + T_RESULT, self.ram.r32(a).wrapping_sub(self.ram.r32(b)));
                next
            }
            // a = the address of b
            7 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.ram.w32(a, b);
                next
            }
            // a = a code offset as an address, and back
            8 | 9 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let y = self.ram.r32(b);
                self.ram.w32(a, if sub == 8 { y.wrapping_add(base) } else { y.wrapping_sub(base) });
                next
            }
            // push the address of a; pop into a
            0xa => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP).wrapping_sub(4);
                self.ram.w32(regs + T_SP, sp);
                self.ram.w32(sp, a);
                next
            }
            0xb => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                self.ram.w32(a, self.ram.r32(sp));
                self.ram.w32(regs + T_SP, sp + 4);
                next
            }
            // a = the word b of the code table that follows
            0xc => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let i = self.ram.r32(b);
                let w = self.ram.r32(i.wrapping_mul(4).wrapping_add(self.ram.r32(p)).wrapping_add(base));
                self.ram.w32(a, w);
                p + 4
            }
            // jump to the code offset in a; conditional on the last result (not taken: past the next word)
            0x14..=0x1c => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let skip = match sub {
                    0x14 => false,
                    0x15 => result != 0,
                    0x16 => result == 0,
                    0x17 => result < 1,
                    0x18 | 0x1c => result < 0,
                    0x19 | 0x1b => result >= 0,
                    _ => result > 0,
                };
                if skip {
                    return Some(next + 4);
                }
                self.ram.r32(a).wrapping_add(base)
            }
            // call the code offset in a; conditional (not taken: the next instruction)
            0x1d..=0x25 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let skip = match sub {
                    0x1d => false,
                    0x1e => result != 0,
                    0x1f => result == 0,
                    0x20 => result < 1,
                    0x21 | 0x25 => result < 0,
                    0x22 | 0x24 => result >= 0,
                    _ => result > 0,
                };
                if skip {
                    return Some(next);
                }
                let sp = self.ram.r32(regs + T_SP).wrapping_sub(4);
                self.ram.w32(regs + T_SP, sp);
                self.ram.w32(sp, next);
                self.ram.r32(a).wrapping_add(base)
            }
            // a debug print of a's word ("0x%08x ", 0x14a080)
            0 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let buf = self.libc_frame_enter(0x100);
                let w = self.ram.r32(a);
                self.f_1ebd30(buf, 0x0020_cdb8, [w, 0, 0, 0, 0, 0]);
                self.f_14a080(ctx, buf);
                self.libc_frame_leave(buf, 0x100);
                next
            }
            // thread a started at the code offset b (01.03 with the target in an operand)
            0x26 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let n = self.ram.r32(a);
                let v = self.ram.r32(ctx + 0x10);
                let t = v.wrapping_add(n.wrapping_mul(0x60));
                self.ram.w32(t + 0x58, self.ram.r32(b).wrapping_add(base));
                self.ram.w32(t, 0);
                let running = self.ram.r32(v + 4);
                let hi = (running as i32) >> 16;
                let stack = |m: &Self| (m.ram.ri32(ctx + 4).wrapping_sub(n as i32)).wrapping_mul(m.ram.ri32(ctx + 0xc)).wrapping_mul(4).wrapping_add(m.ram.ri32(ctx + 0x18));
                if (-4..0).contains(&hi) {
                    if running & 0xffff == n {
                        return Some(next);
                    }
                    let sp = stack(self);
                    let v = self.ram.r32(ctx + 0x10);
                    self.ram.wi32(v.wrapping_add(n.wrapping_mul(0x60)) + 0x5c, sp);
                    return Some(next);
                }
                let sp = stack(self);
                let v = self.ram.r32(ctx + 0x10);
                self.ram.wi32(v.wrapping_add(n.wrapping_mul(0x60)) + 0x5c, sp);
                let v = self.ram.r32(ctx + 0x10);
                if self.ram.r16(v + 4) as u32 == n {
                    return Some(self.ram.r32(v.wrapping_add(n.wrapping_mul(0x60)) + 0x58));
                }
                next
            }
            _ => return None,
        })
    }

    // ---- op 06: 16-bit integers (op 04's operations on halfwords; the last result sign-extended)

    fn op_short(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        // 0x16: a word = b's halfword, sign extended (result)
        if sub == 0x16 {
            let (a, b, next) = self.operand2(ctx, regs, ip);
            let v = self.ram.r16(b) as i16 as i32;
            self.ram.wi32(a, v);
            self.ram.wi32(regs + T_RESULT, v);
            return Some(next);
        }
        let one = matches!(sub, 0 | 5 | 6);
        let (a, b, next) = if one {
            let (a, n) = self.operand1(ctx, regs, ip);
            (a, a, n)
        } else {
            self.operand2(ctx, regs, ip)
        };
        let (x, y) = (self.ram.r16(a) as i16, self.ram.r16(b) as i16);
        let set = |m: &mut Self, v: i16| {
            m.ram.w16(a, v as u16);
            m.ram.wi32(regs + T_RESULT, v as i32);
        };
        match sub {
            0 => {}
            1 => self.ram.wf32(a, y as f32),
            2 | 0x13 => set(self, y),
            3 => self.ram.wi32(regs + T_RESULT, (x & y) as i32),
            4 => set(self, x & !y),
            5 => set(self, x.wrapping_add(1)),
            6 => set(self, x.wrapping_sub(1)),
            7 => set(self, x.wrapping_add(y)),
            8 => set(self, x.wrapping_sub(y)),
            9 => set(self, x.wrapping_mul(y)),
            0xa => set(self, if y == 0 { 0 } else { x.wrapping_div(y) }),
            0xb => set(self, ((x as i32) << (y as i32 & 0x1f)) as i16),
            0xc => set(self, ((x as i32) >> (y as i32 & 0x1f)) as i16),
            0xd => set(self, x & y),
            0xe => set(self, x | y),
            0xf => set(self, x ^ y),
            0x10 => set(self, !y),
            0x11 => self.ram.wi32(regs + T_RESULT, x as i32 - y as i32),
            0x12 => set(self, y.wrapping_neg()),
            // clamp to [b, the stack's top] (popped)
            0x14 => {
                let top = self.ram.ri32(self.ram.r32(regs + T_SP));
                let v = if (x as i32) < y as i32 {
                    y
                } else if top < x as i32 {
                    top as i16
                } else {
                    x
                };
                set(self, v);
                self.drop_top(regs);
            }
            0x15 => {
                let top = self.ram.ri32(self.ram.r32(regs + T_SP));
                let r = (self.rand() & 0x7fff) as i32;
                let t = (top - y as i32).wrapping_mul(r);
                let t = if t < 0 { t + 0x7fff } else { t };
                set(self, ((t >> 15) + y as i32) as i16);
                self.drop_top(regs);
            }
            _ => return None,
        }
        Some(next)
    }

    // ---- op 05: 8-bit integers (op 04's operations on bytes; the last result sign-extended)

    fn op_byte(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        // 0x16: a word = b's byte, sign extended (result)
        if sub == 0x16 {
            let (a, b, next) = self.operand2(ctx, regs, ip);
            let v = self.ram.r8(b) as i8 as i32;
            self.ram.wi32(a, v);
            self.ram.wi32(regs + T_RESULT, v);
            return Some(next);
        }
        let one = matches!(sub, 0 | 5 | 6);
        let (a, b, next) = if one {
            let (a, n) = self.operand1(ctx, regs, ip);
            (a, a, n)
        } else {
            self.operand2(ctx, regs, ip)
        };
        let (x, y) = (self.ram.r8(a) as i8, self.ram.r8(b) as i8);
        let set = |m: &mut Self, v: i8| {
            m.ram.w8(a, v as u8);
            m.ram.wi32(regs + T_RESULT, v as i32);
        };
        match sub {
            0 => {}
            1 => self.ram.wf32(a, y as f32),
            2 | 0x13 => set(self, y),
            3 => self.ram.wi32(regs + T_RESULT, (x & y) as i32),
            4 => set(self, x & !y),
            5 => set(self, x.wrapping_add(1)),
            6 => set(self, x.wrapping_sub(1)),
            7 => set(self, x.wrapping_add(y)),
            8 => set(self, x.wrapping_sub(y)),
            9 => set(self, x.wrapping_mul(y)),
            0xa => set(self, if y == 0 { 0 } else { (x as i32 / y as i32) as i8 }),
            0xb => set(self, ((x as i32) << (y as i32 & 0x1f)) as i8),
            0xc => set(self, ((x as i32) >> (y as i32 & 0x1f)) as i8),
            0xd => set(self, x & y),
            0xe => set(self, x | y),
            0xf => set(self, x ^ y),
            0x10 => set(self, !y),
            0x11 => self.ram.wi32(regs + T_RESULT, x as i32 - y as i32),
            0x12 => set(self, y.wrapping_neg()),
            // clamp to [b, the stack's top] (popped)
            0x14 => {
                let top = self.ram.ri32(self.ram.r32(regs + T_SP));
                let v = if (x as i32) < y as i32 {
                    y
                } else if top < x as i32 {
                    top as i8
                } else {
                    x
                };
                set(self, v);
                self.drop_top(regs);
            }
            0x15 => {
                let r = (self.rand() & 0x7fff) as i32;
                let top = self.ram.ri32(self.ram.r32(regs + T_SP));
                let t = (top - y as i32).wrapping_mul(r);
                let t = if t < 0 { t + 0x7fff } else { t };
                set(self, ((t >> 15) + y as i32) as i8);
                self.drop_top(regs);
            }
            _ => return None,
        }
        Some(next)
    }

    // ---- op 07: floats

    fn op_float(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        if sub == 0 {
            let (_, next) = self.operand1(ctx, regs, ip);
            return Some(next);
        }
        if sub > 0x10 {
            return None;
        }
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let (x, y) = (self.ram.rf32(a), self.ram.rf32(b));
        let sp = self.ram.r32(regs + T_SP);
        let sines = self.ram.r32(super::sprite::SINE_TABLE);
        let sin = |m: &Self, g: i32| m.ram.rf32(sines + (g.wrapping_add(2) as u32 & 0xfffc));
        let cos = |m: &Self, g: i32| m.ram.rf32(sines + 4 * ((((g.wrapping_add(2) >> 2) as u32) + 0x1000) & 0x3fff));
        match sub {
            1 => {
                self.ram.wi32(a, y as i32);
                self.ram.wi32(regs + T_RESULT, y as i32);
            }
            2 => self.ram.wf32(a, y),
            3 => self.ram.wf32(a, x + y),
            4 => self.ram.wf32(a, x - y),
            5 => self.ram.wf32(a, x * y),
            6 => self.ram.wf32(a, x / y),
            // the comparison: 1 above b, -1 below, 0 within the game's epsilons
            7 => {
                let v = if x - y > self.ram.rf32(FLOAT_EPSILON) {
                    1
                } else if y - x > self.ram.rf32(FLOAT_EPSILON + 4) {
                    -1
                } else {
                    0
                };
                self.ram.wi32(regs + T_RESULT, v);
            }
            8 => self.ram.wf32(a, -y),
            9 => self.ram.wf32(a, y.sqrt()),
            0xa => self.ram.wf32(a, 1.0 / y.sqrt()),
            // b an angle (an int, 0x10000 a turn) by the game's sine table
            0xb => {
                let v = sin(self, self.ram.ri32(b));
                self.ram.wf32(a, v);
            }
            0xc => {
                let v = cos(self, self.ram.ri32(b));
                self.ram.wf32(a, v);
            }
            0xd => {
                let g = self.ram.ri32(b);
                let v = sin(self, g) / cos(self, g);
                self.ram.wf32(a, v);
            }
            // a (an int angle) = the direction of (top, b) (popped)
            0xe => {
                let v = game_atan2(y, self.ram.rf32(sp));
                self.ram.wi32(a, v);
                self.drop_top(regs);
            }
            // a clamped to [b, top] (popped)
            0xf => {
                let top = self.ram.rf32(sp);
                let v = if x < y {
                    y
                } else if top < x {
                    top
                } else {
                    x
                };
                self.ram.wf32(a, v);
                self.drop_top(regs);
            }
            // a = random in [b, top) (popped)
            _ => {
                let r = self.rand() as f32;
                let top = self.ram.rf32(sp);
                self.ram.wf32(a, (top - y) * r * 4.656_613e-10 + y);
                self.drop_top(regs);
            }
        }
        Some(next)
    }

    // ---- op 0a: float vectors (the game does these on VU0; here plain float arithmetic)

    fn v4(&self, a: u32) -> [f32; 4] {
        [self.ram.rf32(a), self.ram.rf32(a + 4), self.ram.rf32(a + 8), self.ram.rf32(a + 12)]
    }

    fn set_v4(&mut self, a: u32, v: [f32; 4]) {
        for (k, x) in v.iter().enumerate() {
            self.ram.wf32(a + 4 * k as u32, *x);
        }
    }

    fn op_vector(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let sp = self.ram.r32(regs + T_SP);
        let pop = |m: &mut Self, n: u32| m.ram.w32(regs + T_SP, sp + n);
        let len3 = |v: [f32; 4]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let dot3 = |a: [f32; 4], b: [f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        Some(match sub {
            // a = b as ints (each component truncated)
            1 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.v4(b);
                for (k, x) in v.iter().enumerate() {
                    self.ram.wi32(a + 4 * k as u32, *x as i32);
                }
                next
            }
            2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.v4(b);
                self.set_v4(a, v);
                next
            }
            // a = b + / - / × the vector the stack's top points at (popped)
            3..=5 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (self.v4(b), self.v4(self.ram.r32(sp)));
                let v: [f32; 4] = std::array::from_fn(|k| match sub {
                    3 => x[k] + y[k],
                    4 => x[k] - y[k],
                    _ => x[k] * y[k],
                });
                self.set_v4(a, v);
                pop(self, 4);
                next
            }
            // a = b / or × the scalar on the stack (popped)
            6 | 7 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, k) = (self.v4(b), self.ram.rf32(sp));
                let f = if sub == 6 { 1.0 / k } else { k };
                self.set_v4(a, x.map(|c| c * f));
                pop(self, 4);
                next
            }
            // last result: 0 when a and b are equal within the game's epsilon, else 1
            8 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let eps = self.ram.rf32(VECTOR_EPSILON);
                let (x, y) = (self.v4(a), self.v4(b));
                let near = (0..4).all(|k| x[k] - y[k] < eps);
                self.ram.w32(regs + T_RESULT, if near { 0 } else { 1 });
                next
            }
            9 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.v4(b).map(|c| -c);
                self.set_v4(a, v);
                next
            }
            // a = the four floats on the stack, the last pushed first (popped)
            0xa => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let t = self.v4(sp);
                self.set_v4(a, [t[3], t[2], t[1], t[0]]);
                pop(self, 16);
                next
            }
            // a = b's xyz normalised (w 0)
            0xb => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.v4(b);
                let q = 1.0 / len3(v);
                self.set_v4(a, [v[0] * q, v[1] * q, v[2] * q, 0.0]);
                next
            }
            0xc | 0xd => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.v4(b);
                self.ram.wf32(a, if sub == 0xc { dot3(v, v) } else { len3(v) });
                next
            }
            // a = |b - top|² / |b - top| (popped)
            0xe | 0xf => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (self.v4(b), self.v4(self.ram.r32(sp)));
                let d = [x[0] - y[0], x[1] - y[1], x[2] - y[2], 0.0];
                self.ram.wf32(a, if sub == 0xe { dot3(d, d) } else { len3(d) });
                pop(self, 4);
                next
            }
            // a = b × top (w 0, popped)
            0x10 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (self.v4(b), self.v4(self.ram.r32(sp)));
                self.set_v4(a, [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0], 0.0]);
                pop(self, 4);
                next
            }
            0x11 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (self.v4(b), self.v4(self.ram.r32(sp)));
                self.ram.wf32(a, dot3(x, y));
                pop(self, 4);
                next
            }
            // a = b·t + c·(1 - t): t and c's address on the stack (popped)
            0x12 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let t = self.ram.rf32(sp);
                let (x, y) = (self.v4(b), self.v4(self.ram.r32(sp + 4)));
                let v: [f32; 4] = std::array::from_fn(|k| x[k] * t + y[k] * (1.0 - t));
                self.set_v4(a, v);
                pop(self, 8);
                next
            }
            // a = the matrix b (4 rows) × the vector top points at (popped)
            0x13 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.v4(self.ram.r32(sp));
                let rows = [self.v4(b), self.v4(b + 16), self.v4(b + 32), self.v4(b + 48)];
                let r: [f32; 4] = std::array::from_fn(|k| rows[0][k] * v[0] + rows[1][k] * v[1] + rows[2][k] * v[2] + rows[3][k] * v[3]);
                self.set_v4(a, r);
                pop(self, 4);
                next
            }
            // a clamped to [b, top] (scalars, popped)
            0x14 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (lo, hi) = (self.ram.rf32(b), self.ram.rf32(sp));
                let v = self.v4(a).map(|c| c.max(lo).min(hi));
                self.set_v4(a, v);
                pop(self, 4);
                next
            }
            // a = random in [b, top) per component (scalars, popped)
            0x15 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (lo, hi) = (self.ram.rf32(b), self.ram.rf32(sp));
                for k in 0..4 {
                    let r = self.rand() as f32;
                    self.ram.wf32(a + 4 * k, (hi - lo) * r * 4.656_613e-10 + lo);
                }
                pop(self, 4);
                next
            }
            // push a's four floats
            0x18 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = self.v4(a);
                let mut p = sp;
                for c in v {
                    p = p.wrapping_sub(4);
                    self.ram.wf32(p, c);
                }
                self.ram.w32(regs + T_SP, p);
                next
            }
            // a debug print of the vector a ("(%4.2f,%4.2f,%4.2f,%4.2f)", 0x14a080; the program's sprintf of the
            // four doubles is formatted here)
            0 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = self.v4(a);
                let d: Vec<f64> = v.iter().map(|&c| f64::from_bits(self.f_1ea918(c))).collect();
                let text = format!("({:4.2},{:4.2},{:4.2},{:4.2})", d[0], d[1], d[2], d[3]);
                let buf = self.libc_frame_enter(0x100);
                let bytes = text.as_bytes();
                let n = bytes.len().min(0xff);
                self.ram.write(buf, &bytes[..n]);
                self.ram.w8(buf + n as u32, 0);
                self.f_14a080(ctx, buf);
                self.libc_frame_leave(buf, 0x100);
                next
            }
            // a = the rotation angles b as a direction (0x121b64); a = the direction b as angles (0x121ac4)
            0x16 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_121b64(a, b);
                next
            }
            0x17 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_121ac4(a, b);
                next
            }
            // a = four words popped (the last pushed first), each as an unsigned int made a float
            0x19 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                for k in [3u32, 2, 1, 0] {
                    let sp = self.ram.r32(regs + T_SP);
                    let u = self.f_1ea818(self.ram.rf32(sp));
                    self.ram.w32(regs + T_SP, sp.wrapping_add(4));
                    self.ram.wf32(a + 4 * k, u as f32);
                }
                next
            }
            // a = the direction of the angles b (about y) and the stack's top (elevation, popped) (0x121170)
            0x1a => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let top = self.ram.r32(sp);
                self.f_121170(a, self.ram.r32(b), top, 0.0);
                pop(self, 4);
                next
            }
            _ => return None,
        })
    }

    // ---- op 0f: texture sets

    fn op_texset(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // load the set named inline with flags a
            0 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let name = self.ram.cstr(p);
                let flags = self.ram.r32(a);
                let rec = self.texset_load(&name, flags);
                self.set_result(regs, rec);
                self.after_string(p)
            }
            // the same, the name's address in b
            1 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let name = self.ram.cstr(self.ram.r32(b));
                let rec = self.texset_load(&name, self.ram.r32(a));
                self.set_result(regs, rec);
                next
            }
            // the texture-memory cursor
            2 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.ram.w32(TEX_CURSOR, self.ram.r32(a));
                next
            }
            // a set's texture b's width / height; its image count
            4 | 5 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let table = self.ram.r32(self.ram.r32(a) + super::texsets::R_TABLE);
                let ent = self.ram.r32(b).wrapping_mul(0x24).wrapping_add(table);
                let v = self.ram.r32(ent + if sub == 4 { 0x14 } else { 0x18 });
                self.set_result(regs, v);
                next
            }
            6 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = self.ram.r32(self.ram.r32(a) + super::texsets::R_IMAGES);
                self.set_result(regs, v);
                next
            }
            // set a's word +0x24 with b (0x10dfbc)
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let w = self.ram.r32(self.ram.r32(a) + 0x24);
                self.f_10dfbc(w, self.ram.r32(b));
                next
            }
            // the image functions 0x172ce4 .. 0x172ea4 with the name after the operands, a (its address), b (07: its
            // address; else its value) and the stack's top (popped)
            7..=0xb => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let top = self.ram.r32(sp);
                match sub {
                    7 => self.f_172ce4(p, a, b, top),
                    8 => self.f_172d54(p, a, self.ram.r32(b), top),
                    9 => self.f_172dc4(p, a, self.ram.r32(b), top),
                    0xa => self.f_172e34(p, a, self.ram.r32(b), top),
                    _ => self.f_172ea4(p, a, self.ram.r32(b), top),
                }
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
                self.after_string(p)
            }
            // 0x172604 (a, b, the stack's top popped); 0x17290c (a, b); 0x172488 (a); 0x1723b4 (a, b): the result
            0xc => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let _ = sp;
                let r = self.f_172604(self.ram.r32(a), self.ram.r32(b));
                self.set_result(regs, r);
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
                next
            }
            0xd => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let r = self.f_17290c(self.ram.r32(a), self.ram.r32(b));
                self.set_result(regs, r);
                next
            }
            0xe => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let r = self.f_172488(self.ram.r32(a));
                self.set_result(regs, r);
                next
            }
            0xf => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let r = self.f_1723b4(self.ram.r32(a), self.ram.r32(b));
                self.set_result(regs, r);
                next
            }
            _ => return None,
        })
    }

    // ---- op 18: the screen

    fn op_screen(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // the clear colour from the operand's three bytes (red, green, blue)
            6 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let (r, g, b) = (self.ram.r8(a), self.ram.r8(a + 1), self.ram.r8(a + 2));
                self.set_clear_colour(r, g, b);
                next
            }
            _ => return None,
        })
    }

    // ---- op 16: the GS's draw state for the 2D primitives

    fn op_gs(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // PRIM bits: fog a, alpha blending b, antialiasing (the stack's top, popped)
            2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let top = self.top(regs);
                let bits = self.ram.r32(PRIM_BITS) & !0xe0 | (self.ram.r32(a) & 1) << 5 | (self.ram.r32(b) & 1) << 6 | (top & 1) << 7;
                self.ram.w32(PRIM_BITS, bits);
                self.drop_top(regs);
                next
            }
            // the blend equation b (the game's table of ALPHA forms); a: the per-pixel alpha switch
            3 => {
                let (_a, b, next) = self.operand2(ctx, regs, ip);
                const FORMS: [(u32, u64); 20] = [
                    (0, 0x24),
                    (1, 0x48),
                    (2, 0x42),
                    (3, 0x48),
                    (4, 0x42),
                    (5, 0x44),
                    (6, 0x04),
                    (7, 0x49),
                    (8, 0x46),
                    (9, 0x4a),
                    (0x11, 0x58),
                    (0x12, 0x52),
                    (0x13, 0x58),
                    (0x14, 0x52),
                    (0x15, 0x54),
                    (0x16, 0x14),
                    (0x17, 0x59),
                    (0x18, 0x56),
                    (0x19, 0x5a),
                    (0x1a, 0x5a),
                ];
                if let Some(&(_, f)) = FORMS.iter().find(|(k, _)| *k == self.ram.r32(b)) {
                    self.gs_alpha = f;
                }
                next
            }
            // the alpha test: mode a, its method b, reference (the stack's second word), fail (its top) (both popped)
            5 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                let (aref, fail, mode, method) = (self.ram.r8(sp.wrapping_add(4)) as u64, self.ram.r8(sp) as u64, self.ram.r32(a), self.ram.r8(b) as u64);
                let afail = match mode & 3 {
                    1 => 3,
                    2 => 2,
                    _ => 1,
                };
                self.gs_test =
                    (mode as u64 >> 4) & 1 | (method & 0xff) << 1 | (aref & 0xff) << 4 | (fail & 0xff) << 12 | ((mode as u64 >> 8) & 1) << 14 | ((mode as u64 >> 12) & 1) << 15 | afail << 17 | 0x10000;
                self.drop_top(regs);
                self.drop_top(regs);
                next
            }
            // the packet's flush
            0x16 => ip + 4,
            _ => return None,
        })
    }

    // ---- op 1f: sprites

    fn op_sprite(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
        Some(match sub {
            // a filled box: its centre a, b; its width, height, colour, draw flags and depth popped (top first)
            0xc => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                let pop = |m: &Self, k: u32| m.ram.r32(sp.wrapping_add(4 * k));
                let (w, h, colour, df, z) = (pop(self, 0) as i32, pop(self, 1) as i32, pop(self, 2), pop(self, 3), pop(self, 4));
                let sx = self.ram.r16(SCREEN_OFFSET) as i16 as i32;
                let sy = self.ram.r16(SCREEN_OFFSET + 2) as i16 as i32;
                let x = self.ram.ri32(a) - w / 2 + sx;
                let y = self.ram.ri32(b) - h / 2 + sy;
                self.prim_scaled_uv(df, x + w / 2, y + h / 2, z, w, h, colour.to_le_bytes(), 0, [0, 0, w, h]);
                self.ram.w32(regs + T_SP, sp.wrapping_add(0x14));
                next
            }
            // the system font's place (the vector at a: x, y on screen, then its x and y scale)
            0xb => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = a;
                let sx = self.ram.r16(SCREEN_OFFSET) as i32;
                let sy = self.ram.r16(SCREEN_OFFSET + 2) as i32;
                self.ram.w16(SYSTEM_FONT_AT, (self.ram.rf32(v) as i32 + sx) as u16);
                self.ram.w16(SYSTEM_FONT_AT + 2, (self.ram.rf32(v + 4) as i32 + sy) as u16);
                self.ram.wf32(SYSTEM_FONT_SCALE, self.ram.rf32(v + 8));
                self.ram.wf32(SYSTEM_FONT_SCALE + 4, self.ram.rf32(v + 12));
                next
            }
            // a sprite from the record (code offset) after the operands: set a, layer b, the position and the scale
            // vectors' addresses on the stack (popped); 1 at its bucket's front
            0 | 1 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let def = self.ram.r32(p).wrapping_add(base);
                let sp = self.ram.r32(regs + T_SP);
                let (scale, pos) = (self.ram.r32(sp), self.ram.r32(sp + 4));
                let s = self.sprite_create(def, self.ram.r32(a), ctx, self.ram.ri32(b), pos, scale, sub == 1);
                self.set_result(regs, s);
                self.ram.w32(regs + T_SP, sp + 8);
                p + 4
            }
            // sprite a's animation restarted at the record after the operands (run at once when b)
            2 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let s = self.ram.r32(a);
                if s == 0 {
                    return Some(p + 4);
                }
                self.ram.w32(s + 4, self.ram.r32(s + 4) & !0x40_0000);
                let anim = self.ram.r32(p).wrapping_add(base);
                self.ram.w32(s + 0x1c, anim);
                self.ram.w32(s + 0x18, anim);
                for o in [0x20u32, 0x24, 0x28, 0x2c, 0x30, 0x64, 0x6c, 0x74] {
                    self.ram.w32(s + o, 0);
                }
                if self.ram.r32(b) != 0 {
                    self.sprite_animate(s);
                }
                p + 4
            }
            // wait for sprite a's animation to be done
            3 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let s = self.ram.r32(a);
                if s != 0 && self.ram.r32(s + 4) & 0x40_0000 == 0 {
                    return Some(0);
                }
                next
            }
            // sprite a's image b
            5 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let s = self.ram.r32(a);
                if self.ram.r32(s + 4) & 0xc0 == 0 {
                    let i = self.ram.r32(b);
                    let table = self.ram.r32(self.ram.r32(s + 0xc) + super::texsets::R_TABLE);
                    self.ram.w32(s + 0x10, i.wrapping_mul(0x24).wrapping_add(table));
                    self.ram.w32(s + 0x14, i);
                }
                next
            }
            // sprite a's +0x50..0x58 = the vector the stack's top points at (popped)
            4 => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, next) = self.operand1(ctx, regs, ip);
                let s = self.ram.r32(a);
                let v = self.ram.r32(sp);
                for k in 0..3 {
                    self.ram.w32(s + 0x50 + 4 * k, self.ram.r32(v + 4 * k));
                }
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
                next
            }
            // 0x110f78 (a, b); 0x111078 (operands decoded, unused)
            6 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_110f78(self.ram.r32(a), self.ram.r32(b));
                next
            }
            7 => {
                let (_a, _b, next) = self.operand2(ctx, regs, ip);
                self.f_111078();
                next
            }
            // 0x1112f0 with the string after the operands, then the packet's flush (0x11c2d8)
            8 => {
                let (_a, _b, p) = self.operand2(ctx, regs, ip);
                self.f_1112f0(p);
                self.f_11c2d8();
                self.after_string(p)
            }
            9 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.f_1110fc(self.ram.r32(a));
                next
            }
            // the words 0x1f3f38 (a = 0: b) or 0x1f3f38 = -1 and 0x1f3f54 = b (a = 1)
            0xa => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                match self.ram.r32(a) {
                    0 => self.ram.w32(0x001f_3f38, self.ram.r32(b)),
                    1 => {
                        self.ram.w32(0x001f_3f38, u32::MAX);
                        self.ram.w32(0x001f_3f54, self.ram.r32(b));
                    }
                    _ => {}
                }
                next
            }
            // a front-end task at priority 0x19 by a: 0 0x1af68c (0x48 bytes), 1 0x1b0410 (0x58 bytes, its word 1
            // -1), 2 0x1b8084 (0x48 bytes); its word 0 cleared; the task the result
            0xd => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let (update, size) = match self.ram.r32(a) {
                    0 => (0x001a_f68c, 0x48),
                    1 => (0x001b_0410, 0x58),
                    2 => (0x001b_8084, 0x48),
                    _ => return Some(next),
                };
                let t = self.f_1248ac(0x19, update, size);
                self.set_result(regs, t);
                self.ram.w32(t, 0);
                if size == 0x58 {
                    self.ram.w32(t + 4, u32::MAX);
                }
                next
            }
            _ => return None,
        })
    }

    // ---- op 20: globals

    fn op_global(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
        Some(match sub {
            // a menu from the record (code offset) after the operands: texture set a, layer b
            0 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let rec = self.ram.r32(p).wrapping_add(base);
                let (set, layer) = (self.ram.r32(a), self.ram.r32(b));
                let m = self.menu_create(ctx, regs, rec, set, layer);
                self.set_result(regs, m);
                p + 4
            }
            // menu a's items (b: the current one only) restarted at the animation after the operands
            1 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let m = self.ram.r32(a);
                let anim = self.ram.r32(p).wrapping_add(self.ram.r32(self.ram.r32(self.ram.r32(m + 8) + 0x10) + 0x5c));
                if self.ram.r32(b) == 0 {
                    for i in 0..20u32 {
                        let s = self.ram.r32(m + 0xe4 + 4 * i);
                        if s != 0 && s != u32::MAX {
                            self.sprite_restart(s, anim);
                        }
                    }
                } else {
                    let cur = self.ram.r32(m + 0x20).wrapping_mul(self.ram.r32(m + 0x34)).wrapping_add(self.ram.r32(m + 0x30));
                    let s = self.ram.r32(m + 0xe4 + 4 * cur);
                    if s != 0 && s != u32::MAX {
                        self.sprite_restart(s, anim);
                    }
                }
                p + 4
            }
            // menu a's cursor: column b, row the stack's top (popped)
            2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let m = self.ram.r32(a);
                let sp = self.ram.r32(regs + T_SP);
                self.ram.w32(m + 0x30, self.ram.r32(b));
                self.ram.w32(m + 0x34, self.ram.r32(sp));
                self.ram.w32(regs + T_SP, sp.wrapping_add(4));
                next
            }
            // menu a's item at column b, row the stack's top (popped) removed: its sprite ended, the slot marked empty
            // (0xf: -1, kept out; 0x10: 0, made again)
            0xf | 0x10 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let m = self.ram.r32(a);
                let sp = self.ram.r32(regs + T_SP);
                let i = self.ram.r32(m + 0x20).wrapping_mul(self.ram.r32(sp)).wrapping_add(self.ram.r32(b));
                let slot = m.wrapping_add(0xe4).wrapping_add(i.wrapping_mul(4));
                let sprite = self.ram.r32(slot);
                if sprite != 0 && sprite != u32::MAX {
                    self.ram.w32(sprite, 0xf0);
                }
                self.ram.w32(slot, if sub == 0xf { u32::MAX } else { 0 });
                self.ram.w32(regs + T_SP, sp.wrapping_add(4));
                next
            }
            // menu a's current item (column + row × columns)
            3 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let m = self.ram.r32(a);
                let cur = self.ram.r32(m + 0x20).wrapping_mul(self.ram.r32(m + 0x34)).wrapping_add(self.ram.r32(m + 0x30));
                self.set_result(regs, cur);
                next
            }
            // menu a restarted (5) or finished (6) at its next frame
            5 | 6 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let m = self.ram.r32(a);
                let f = self.ram.r32(m + 4);
                self.ram.w32(m + 4, if sub == 5 { (f & !0x12_0000) | 0x4_0000 } else { (f & !0x16_0000) | 0x8_0000 });
                next
            }
            // menu a started (its items made and shown); its items frozen again
            4 | 7 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let m = self.ram.r32(a);
                let f = self.ram.r32(m + 4);
                self.ram.w32(m + 4, if sub == 4 { (f & !0x14_0000) | 0x2_0000 } else { (f & !0x6_0000) | 0x10_0000 });
                next
            }
            8 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let m = self.ram.r32(a);
                self.ram.w32(m + 4, self.ram.r32(m + 4) & !0x10_0000);
                next
            }
            0x11 => {
                let (a, _b, next) = self.operand2(ctx, regs, ip);
                self.ram.w32(MENU_TABLE, self.ram.r32(a));
                next
            }
            // a value stepped by the pads (0x159b28): a's flags (1 left / right, 2 up / down; 0x10 / 0x20 wrap; pads 1
            // and 2 by 0x100 / 0x200), b the value, the count popped: the value (result)
            9 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let flags = self.ram.r32(a);
                let mut v = self.ram.ri32(b);
                let sp = self.ram.r32(regs + T_SP);
                let n = self.ram.ri32(sp);
                for k in 0..4u32 {
                    if (k == 0 && flags & 0x100 == 0) || (k == 1 && flags & 0x200 == 0) {
                        continue;
                    }
                    let repeat = self.ram.r16(super::ram_map::PADS + 0x40 * k + 0x10);
                    if flags & 1 != 0 {
                        if repeat & 0x2000 != 0 {
                            v += 1;
                        } else if repeat & 0x8000 != 0 {
                            v -= 1;
                        }
                    } else if flags & 2 != 0 {
                        if repeat & 0x4000 != 0 {
                            v += 1;
                        } else if repeat & 0x1000 != 0 {
                            v -= 1;
                        }
                    }
                }
                let wrap = if flags & 1 != 0 {
                    Some(flags & 0x10 != 0)
                } else if flags & 2 != 0 {
                    Some(flags & 0x20 != 0)
                } else {
                    None
                };
                match wrap {
                    Some(true) => {
                        if v >= n {
                            v = 0;
                        } else if v < 0 {
                            v = n - 1;
                        }
                    }
                    Some(false) => {
                        if v >= n {
                            v = n - 1;
                        } else if v < 0 {
                            v = 0;
                        }
                    }
                    None => {}
                }
                self.set_result(regs, v as u32);
                self.ram.w32(regs + T_SP, sp.wrapping_add(4));
                next
            }
            // a = 0: the controller configuration's task started (result); a = 1: wait for task b to end, its answer
            // (task word 1) the result
            0xa => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                match self.ram.r32(a) {
                    0 => {
                        let t = super::task::create(&mut self.ram, 0x1c, super::options::UPDATE_PAD_CONFIG, 0xc);
                        if t != 0 {
                            self.ram.w32(t, 0);
                            self.ram.w32(t + 8, 0);
                        }
                        self.set_result(regs, t);
                    }
                    1 => {
                        let t = self.ram.r32(b);
                        if self.ram.r32(t) != 0xf0 {
                            return Some(0);
                        }
                        let v = self.ram.r32(t + 4);
                        self.set_result(regs, v);
                    }
                    _ => {}
                }
                next
            }
            // a = 0: the easy settings' task in mode b started (result); a = 1: wait for task b to end, its answer
            // (task word 2) the result (0x1b87e0)
            0xb => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                match self.ram.r32(a) {
                    0 => {
                        let t = super::task::create(&mut self.ram, 0x1d, super::options::UPDATE_EASY_SETTINGS, 0x10);
                        if t != 0 {
                            self.ram.w32(t, 0);
                            self.ram.w32(t + 4, self.ram.r32(b));
                        }
                        self.ram.w32(regs + T_R19, t);
                    }
                    1 => {
                        let t = self.ram.r32(b);
                        if self.ram.r32(t) != 0xf0 && self.ram.r32(t) != 0xf1 && self.ram.r32(t.wrapping_sub(8)) != 0 {
                            return Some(0);
                        }
                        let v = self.ram.r32(t + 8);
                        self.ram.w32(regs + T_R19, v);
                    }
                    _ => {}
                }
                next
            }
            // a word of the menus' kept (a = 0: set to b) or read back (a = 1)
            0x14 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                match self.ram.r32(a) {
                    0 => self.ram.w32(MENU_WORD, self.ram.r32(b)),
                    1 => {
                        let w = self.ram.r32(MENU_WORD);
                        self.set_result(regs, w);
                    }
                    _ => {}
                }
                next
            }
            // menu a's item b restarted at the animation the record (b * 0x18 from the menu's +0x28) names by the
            // stack's top (popped): as 1, then the program's 0x1acc78 on the item
            0xc => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                let m = self.ram.r32(a);
                let i = self.ram.r32(b);
                let rec = i.wrapping_mul(0x18).wrapping_add(self.ram.r32(m + 0x28));
                let s = self.ram.r32(m.wrapping_add(0xe4).wrapping_add(i.wrapping_mul(4)));
                if s != 0 && s != u32::MAX {
                    self.ram.w32(s + 4, self.ram.r32(s + 4) & 0xffbf_ffff);
                    let code = self.ram.r32(self.ram.r32(self.ram.r32(m + 8) + 0x10) + 0x5c);
                    let anim = self.ram.r32(self.ram.r32(sp).wrapping_mul(4).wrapping_add(rec)).wrapping_add(code);
                    let item = |me: &Self| me.ram.r32(m.wrapping_add(0xe4).wrapping_add(me.ram.r32(b).wrapping_mul(4)));
                    let s = item(self);
                    self.ram.w32(s + 0x1c, anim);
                    self.ram.w32(s + 0x18, anim);
                    for o in [0x20u32, 0x24, 0x28, 0x2c, 0x30, 0x64, 0x6c, 0x74] {
                        let s = item(self);
                        self.ram.w32(s + o, 0);
                    }
                    let s = item(self);
                    self.f_1acc78(s, 0);
                }
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
                next
            }
            // 0x1b4068 (a)
            0xd => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.f_1b4068(self.ram.r32(a));
                next
            }
            // the memory card's task (0x1c7780 on the record 0x20f260): a = 0 / 1 / 3 started in mode 1 / 2 / 6 (the
            // result); a = 2: wait for task b to end, then the result the word 0x20dd90
            0xe => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let mode = match self.ram.r32(a) {
                    0 => 1,
                    1 => 2,
                    3 => 6,
                    2 => {
                        if self.ram.r32(self.ram.r32(b)) != 0xf0 {
                            return Some(0);
                        }
                        let v = self.ram.r32(0x0020_dd90);
                        self.set_result(regs, v);
                        return Some(next);
                    }
                    _ => return Some(next),
                };
                let r = self.f_1c7780(0x0020_f260, mode);
                self.set_result(regs, r);
                next
            }
            // a = 0: the task 0x1a97a0 (priority 0x19, one word, cleared) started (the result); a = 1: task b ended
            0x13 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                match self.ram.r32(a) {
                    0 => {
                        let t = self.f_1248ac(0x19, 0x001a_97a0, 4);
                        self.ram.w32(t, 0);
                        self.set_result(regs, t);
                    }
                    1 => {
                        let t = self.ram.r32(b);
                        self.ram.w32(t, 0xf0);
                    }
                    _ => {}
                }
                next
            }
            // the word 20.11 keeps, read back
            0x12 => {
                let (_a, _b, next) = self.operand2(ctx, regs, ip);
                let w = self.ram.r32(MENU_TABLE);
                self.ram.w32(regs + T_R19, w);
                self.ram.w32(regs + T_RESULT, w);
                next
            }
            _ => return None,
        })
    }

    /// 22.05: the string after the operands in the UI font a (`draw_text`) and colour b, at the position the stack's
    /// top points to (x, y floats, whole pixels), scaled by the vector the next word points to (both popped); its
    /// depth the program's constant for text.
    /// 22.07: the same with the string's address popped third.
    fn op_text(&mut self, ctx: u32, regs: u32, ip: u32, popped: bool) -> u32 {
        let (a, b, p) = self.operand2(ctx, regs, ip);
        let sp = self.ram.r32(regs + T_SP);
        let (at, sc) = (self.ram.r32(sp), self.ram.r32(sp + 4));
        let (text, pops) = if popped { (self.ram.r32(sp + 8), 0xc) } else { (p, 8) };
        let pos = [self.ram.rf32(at).trunc(), self.ram.rf32(at + 4).trunc(), self.ram.rf32(TEXT_DEPTH)];
        let scale = [self.ram.rf32(sc), self.ram.rf32(sc + 4)];
        let (font, colour) = (self.ram.r32(a), self.ram.r32(b));
        self.draw_text(font, pos, scale, colour, text);
        self.ram.w32(regs + T_SP, sp.wrapping_add(pops));
        if popped {
            p
        } else {
            self.after_string(p)
        }
    }

    /// 22.16: what the player has opened (the play data's unlock words): a = 0, unlock word b masked by the stack's
    /// top (popped); 1 and 2, the two hidden characters' flags; 3, the extra modes' word masked by b.
    fn op_unlocks(&mut self, ctx: u32, regs: u32, ip: u32) -> u32 {
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let unlocks = |m: &Self, k: u32| m.ram.r32(UNLOCKS + 4 * k);
        let v = match self.ram.r32(a) {
            0 => {
                let sp = self.ram.r32(regs + T_SP);
                let k = self.ram.r32(b);
                let w = if k < 4 { unlocks(self, k) } else { 0 };
                let v = w & self.ram.r32(sp);
                self.ram.w32(regs + T_SP, sp.wrapping_add(4));
                v
            }
            1 => (self.ram.r32(HIDDEN_FIRST) != 0 || unlocks(self, 1) & 1 != 0) as u32,
            2 => (self.ram.r32(HIDDEN_SECOND) != 0 || unlocks(self, 1) & 2 != 0) as u32,
            3 => self.ram.r32(EXTRA_MODES) & self.ram.r32(b),
            _ => return next,
        };
        self.set_result(regs, v);
        next
    }

    // ---- op 10: models' objects

    fn op_model(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        {
            let (a, _) = self.operand1(ctx, regs, ip);
            let o = self.ram.r32(a);
            let name = if o > 0x10_0000 && o < 0x200_0000 { self.ram.cstr(self.ram.r32(o + 0x10) + 0x4c) } else { String::new() };
            log::trace!("br3: op 10.{sub:02x} object {o:#x} {name}");
        }
        Some(match sub {
            // an object for set a (b: with its bones' records); 0x19: with the drawing's own copy of the matrices
            0 | 0x19 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.model_object(self.ram.r32(a), self.ram.r32(b) != 0, sub == 0x19);
                self.set_result(regs, o);
                next
            }
            1 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = self.ram.r32(a);
                if o != 0 {
                    self.model_object_free(o);
                }
                next
            }
            2 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = self.ram.r32(a);
                if o != 0 {
                    self.pose(o);
                }
                next
            }
            // object a drawn this frame (0x170688)
            4 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = self.ram.r32(a);
                self.model_draw_now(o);
                next
            }
            // object a drawn with a draw-state word b (0x1056b0)
            0xc => {
                let (a, _b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                if o != 0 {
                    let mats = self.object_matrices(o);
                    self.model_compile(self.ram.r32(o + 0x10), mats, None);
                }
                next
            }
            // the parts' visibility of object a by mode b
            0x13 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                self.model_visibility(o, self.ram.r32(b));
                next
            }
            // the models' draw state (0x100ea8): a, b and two popped words packed as the game's GIF tags take them
            9 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                let (p0, p1) = (self.ram.r32(sp), self.ram.r32(sp + 4));
                self.model_prim = (self.ram.r32(a) & 0xff) | (self.ram.r32(b) & 0xff) << 8 | (p1 & 0xff) << 16 | (p0 & 0xff) << 24;
                self.ram.w32(regs + T_SP, sp.wrapping_add(8));
                next
            }
            // object a drawn (all its parts), or (0xb) the part of motion slot b
            0xa => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = self.ram.r32(a);
                if o != 0 {
                    let mats = self.object_matrices(o);
                    self.model_compile(self.ram.r32(o + 0x10), mats, None);
                }
                next
            }
            0xb => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                let k = if o != 0 { self.model_slot_part(o, self.ram.r32(b)) } else { -1 };
                if k >= 0 {
                    let mats = self.object_matrices(o);
                    self.model_compile(self.ram.r32(o + 0x10), mats, Some(k as u32));
                }
                next
            }
            0x1a => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = self.ram.r32(a);
                self.model_object_freeze(o);
                next
            }
            // the matrix of motion slot b of object a (0 when none)
            0x28 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                let k = self.model_slot_index(o, self.ram.r32(b));
                let v = if k < 0 { 0 } else { self.ram.r32(o + 0x1c).wrapping_add((k as u32) << 6) };
                self.set_result(regs, v);
                next
            }
            // the model's part record of motion slot b (0 when none)
            0x27 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                let k = if o != 0 { self.model_slot_part(o, self.ram.r32(b)) } else { -1 };
                let v = if k < 0 {
                    0
                } else {
                    let set = self.ram.r32(o + 0x10);
                    let model = self.ram.r32(set + super::texsets::R_MODEL);
                    self.ram.r32(model + 8).wrapping_add((k as u32) << 7)
                };
                self.set_result(regs, v);
                next
            }
            _ => return self.op_model_more(ctx, regs, ip, sub),
        })
    }

    /// Op 10's sub-ops the engine's own model code above does not cover: each the game's handler (0x150168)
    /// calling the program's functions.
    fn op_model_more(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        // the part record of motion slot k of object o: its model's parts + k * 0x80
        let part = |m: &Self, o: u32, k: u32| {
            let model = m.ram.r32(m.ram.r32(o + 0x10) + 0x1c);
            k.wrapping_shl(7).wrapping_add(m.ram.r32(model + 8))
        };
        Some(match sub {
            // object a's 0x1701ac (b 0), 0x170924, 0x16f7f4, 0x170880
            3 | 5 | 0xf | 0x11 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = self.ram.r32(a);
                match sub {
                    3 => self.f_1701ac(o, 0),
                    5 => self.f_170924(o),
                    0xf => self.f_16f7f4(o),
                    _ => self.f_170880(o),
                }
                next
            }
            // object a posed (0x16eb68), then its set's 0x10cf30 with its matrices
            6 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = self.ram.r32(a);
                self.f_16eb68(o);
                let o = self.ram.r32(a);
                self.f_10cf30(self.ram.r32(o + 0x10), self.ram.r32(o + 0x1c));
                next
            }
            // the part of motion slot b of object a: its vector set (7, 0x107428) or 0x10745c with the three floats
            // on the stack (the third word first; all three popped)
            7 | 8 => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                let k = self.f_16e44c(o, self.ram.r32(b)) as i32;
                if k >= 0 {
                    let p = part(self, o, k as u32);
                    let (x, y, z) = (self.ram.rf32(sp + 8), self.ram.rf32(sp + 4), self.ram.rf32(sp));
                    if sub == 7 {
                        self.f_107428(p, x, y, z);
                    } else {
                        self.f_10745c(p, x, y, z);
                    }
                }
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(0xc));
                next
            }
            // the part of motion slot b of object a with the stack's top (popped) (0x105638)
            0xd => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                let k = self.f_16e44c(o, self.ram.r32(b));
                if (k as i32) >= 0 {
                    self.f_105638(self.ram.r32(o + 0x10), self.ram.r32(o + 0x1c), k, self.ram.r32(sp));
                }
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
                next
            }
            // 0x16e2a0 (a, b, the halfword after the operands)
            0xe => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                self.f_16e2a0(self.ram.r32(a), self.ram.r32(b), self.ram.r16(p) as i16 as i32 as u32);
                p + 4
            }
            // 0x16fc88, 0x1702bc, 0x1703a0 (a, b)
            0x10 | 0x21 | 0x25 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (self.ram.r32(a), self.ram.r32(b));
                match sub {
                    0x10 => self.f_16fc88(x, y),
                    0x21 => self.f_1702bc(x, y),
                    _ => self.f_1703a0(x, y),
                }
                next
            }
            0x12 => {
                self.f_170594();
                ip + 4
            }
            // object a's set with the program's two light / matrix blocks at 0x1f4760 / 0x1f4590 (0x105900,
            // 0x1059ac)
            0x14 | 0x17 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let set = self.ram.r32(self.ram.r32(a) + 0x10);
                if sub == 0x14 {
                    self.f_105900(set, 0x001f_4760, 0x001f_4590);
                } else {
                    self.f_1059ac(set, 0x001f_4760, 0x001f_4590);
                }
                next
            }
            // the part of motion slot b of object a (0x1059f4)
            0x15 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                let k = self.f_16e44c(o, self.ram.r32(b));
                if (k as i32) >= 0 {
                    self.f_1059f4(self.ram.r32(o + 0x10), k);
                }
                next
            }
            // object a's set with b (0x105a70); with the blocks and b (0x105834)
            0x16 | 0x18 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let set = self.ram.r32(self.ram.r32(a) + 0x10);
                if sub == 0x16 {
                    self.f_105a70(set, self.ram.r32(b));
                } else {
                    self.f_105834(set, 0x001f_4760, self.ram.r32(b), 0x001f_4590);
                }
                // what those sends draw (the engine draws from its own list): the set's model with the object's
                // matrices, its parts visible now (10.13 picks them: the stages draw one group before the fighters,
                // another after)
                self.model_draw_now(self.ram.r32(a));
                next
            }
            // every part of object a's model: its vector set (0x107428) from b's float and the stack's two words
            // (popped)
            0x1b => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                let mut k = 0u32;
                while k < self.ram.r32(self.ram.r32(self.ram.r32(o + 0x10) + 0x1c) + 0xc) {
                    let p = part(self, o, k);
                    let (x, y, z) = (self.ram.rf32(b), self.ram.rf32(sp + 4), self.ram.rf32(sp));
                    self.f_107428(p, x, y, z);
                    k += 1;
                }
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(8));
                next
            }
            // 0x170454, 0x170540, 0x1704c4 (a, b's address)
            0x20 | 0x22 | 0x24 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let x = self.ram.r32(a);
                match sub {
                    0x20 => self.f_170454(x, b),
                    0x22 => self.f_170540(x, b),
                    _ => self.f_1704c4(x, b),
                }
                next
            }
            // b = 0x1704f4 (a)
            0x23 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.f_1704f4(self.ram.r32(a));
                self.ram.w32(b, v);
                next
            }
            // object a's record (0xb0 bytes each from +0x14) of motion slot b (0 when none)
            0x26 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                let k = self.f_16e40c(o, self.ram.r32(b));
                let v = if (k as i32) < 0 { 0 } else { k.wrapping_mul(0xb0).wrapping_add(self.ram.r32(o + 0x14)) };
                self.set_result(regs, v);
                next
            }
            // the model's part record b of object a (0 when b is negative)
            0x29 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let i = self.ram.r32(b);
                let v = if (i as i32) < 0 { 0 } else { part(self, self.ram.r32(a), i) };
                self.set_result(regs, v);
                next
            }
            _ => return None,
        })
    }

    /// The matrices an object is drawn with: a plain model's parts draw from the drawing's copy when it has one
    /// (their packets were bound to it), a boned model's from its matrices.
    fn object_matrices(&self, o: u32) -> u32 {
        let set = self.ram.r32(o + 0x10);
        let model = self.ram.r32(set + super::texsets::R_MODEL);
        let copy = self.ram.r32(o + 0x20);
        if model != 0 && self.ram.r32(model + 0x1c) == 0 && copy != 0 {
            copy
        } else {
            self.ram.r32(o + 0x1c)
        }
    }

    // ---- op 11: motion banks

    fn op_motion(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        match sub {
            // a player for object a: the players' and the banks' counts in the halves after the operands (result)
            0 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let (n, banks) = (self.ram.r16(p) as i16 as i32, self.ram.r16(p + 2) as i16 as i32);
                let o = self.ram.r32(a);
                let pl = if o != 0 { self.motion_player(o, n, banks) } else { 0 };
                self.set_result(regs, pl);
                Some(p + 4)
            }
            1 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let pl = self.ram.r32(a);
                if pl != 0 {
                    heap::free(&mut self.ram, pl);
                }
                Some(next)
            }
            // the bank named by b loaded with the popped flags: a = the bank
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                let name = self.ram.cstr(self.ram.r32(b));
                let rec = self.motion_load(&name, self.ram.r32(sp));
                let bank = if rec != 0 { self.ram.r32(rec + 0x10) } else { 0 };
                self.ram.w32(a, bank);
                self.ram.w32(regs + T_SP, sp.wrapping_add(4));
                Some(next)
            }
            4 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let pl = self.ram.r32(a);
                if pl != 0 {
                    self.motion_advance(pl);
                }
                Some(next)
            }
            // motion b started on player a (0x177510: a0 the player, a1 the motion), the blend's seconds after the
            // operands (result: the bank's number)
            5 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let blend = self.ram.rf32(p);
                let (pl, index) = (self.ram.r32(a), self.ram.r32(b));
                let r = self.motion_start(index, pl, blend);
                self.set_result(regs, r as u32);
                Some(p + 4)
            }
            // the bank named after the operands loaded with flags b: a = the bank
            2 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let name = self.ram.cstr(p);
                let rec = self.motion_load(&name, self.ram.r32(b));
                let bank = if rec != 0 { self.ram.r32(rec + 0x10) } else { 0 };
                self.ram.w32(a, bank);
                Some(self.after_string(p))
            }
            _ => self.op_motion_more(ctx, regs, ip, sub),
        }
    }

    /// Op 11's other sub-ops (the game's handler 0x150ae0): the players' state and the program's motion functions.
    fn op_motion_more(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        // a slot's record (0xb0 bytes each from +0xc) by the player's slot map (+0x30 count, +0x34 halfwords)
        let record = |m: &Self, pl: u32, i: i32| -> u32 {
            if i < 0 {
                0
            } else {
                (i as u32).wrapping_mul(0xb0).wrapping_add(m.ram.r32(pl + 0xc))
            }
        };
        // the motion index i through the player's remap table (+0x28, or +0x2c when mirrored: flag 4)
        let remap = |m: &Self, pl: u32, i: i32| -> i32 {
            let tbl = if m.ram.r32(pl) & 4 == 0 { m.ram.r32(pl + 0x28) } else { m.ram.r32(pl + 0x2c) };
            if i < m.ram.r16(tbl) as i16 as i32 {
                m.ram.r16(tbl.wrapping_add((i as u32).wrapping_mul(2)) + 2) as i16 as i32
            } else {
                i
            }
        };
        Some(match sub {
            // wait for player a's motion to be done (flag 2)
            6 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                if self.ram.r32(self.ram.r32(a)) & 2 != 0 {
                    next
                } else {
                    0
                }
            }
            // player a stepped (0x177d3c); 0x178868
            7 | 8 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let pl = self.ram.r32(a);
                if sub == 7 {
                    self.f_177d3c(pl);
                } else {
                    self.f_178868(pl);
                }
                next
            }
            // 0x177a34 (a, b, the three halfwords after the operands)
            9 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let h = |m: &Self, k: u32| m.ram.r16(p + k) as i16 as i32 as u32;
                self.f_177a34(self.ram.r32(a), self.ram.r32(b), h(self, 0), h(self, 2), h(self, 4));
                p + 8
            }
            // the last result 0x177abc (a, b)
            0xa => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let r = self.f_177abc(self.ram.r32(a), self.ram.r32(b));
                self.ram.w32(regs + T_RESULT, r);
                next
            }
            // the record of player a's slot b (0 past the map or for a free slot)
            0xb => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (pl, i) = (self.ram.r32(a), self.ram.ri32(b));
                let v = if i < self.ram.ri32(pl + 0x30) {
                    let j = self.ram.r16(self.ram.r32(pl + 0x34).wrapping_add((i as u32).wrapping_mul(2))) as i16 as i32;
                    record(self, pl, j)
                } else {
                    0
                };
                self.set_result(regs, v);
                next
            }
            // wait while player a's motion has not reached frame b (at 60 a second; flag 2: done)
            0xc => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let pl = self.ram.r32(a);
                let t = self.ram.r32(b) as f32 / 60.0;
                if self.ram.r32(pl) & 2 != 0 {
                    return Some(next);
                }
                let (start, len) = (self.ram.rf32(pl + 0x10), self.ram.rf32(pl + 0x14));
                let wait = if 0.0 <= len { start + len < t - self.ram.rf32(0x0020_c0a8) } else { t + self.ram.rf32(0x0020_c0ac) < start + len };
                if wait {
                    0
                } else {
                    next
                }
            }
            // player a's +0x18 = frame b / 60
            0xd => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let pl = self.ram.r32(a);
                self.ram.wf32(pl + 0x18, self.ram.r32(b) as f32 / 60.0);
                next
            }
            // 0x1775fc (a, b, the stack's top (popped), the float after the operands as a double): the result
            0xe => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                // the program converts the float to a double for a3, which 0x1775fc does not read: it takes the float
                // still in f12
                let _ = self.f_1ea918(self.ram.rf32(p));
                let r = self.f_1775fc(self.ram.r32(a), self.ram.r32(b), self.ram.r32(sp), self.ram.rf32(p));
                self.set_result(regs, r);
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
                p + 4
            }
            // the last result 0x1775c8 (a); the result 0x179b44 (a), 0x179a84 (a, b)
            0xf => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let r = self.f_1775c8(self.ram.r32(a));
                self.ram.w32(regs + T_RESULT, r);
                next
            }
            0x10 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let r = self.f_179b44(self.ram.r32(a));
                self.set_result(regs, r);
                next
            }
            0x11 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let r = self.f_179a84(self.ram.r32(a), self.ram.r32(b));
                self.set_result(regs, r);
                next
            }
            // the record of player a's motion b (remapped, then through the slot map when below its count)
            0x12 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let pl = self.ram.r32(a);
                let i = remap(self, pl, self.ram.ri32(b));
                let v = if i < self.ram.ri32(pl + 0x30) {
                    let j = self.ram.r16(self.ram.r32(pl + 0x34).wrapping_add((i as u32).wrapping_mul(2))) as i16 as i32;
                    record(self, pl, j)
                } else {
                    record(self, pl, i)
                };
                self.set_result(regs, v);
                next
            }
            // the matrix of object b's motion slot (the stack's top, remapped by player a; popped) (0x16e40c)
            0x13 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                let (pl, o) = (self.ram.r32(a), self.ram.r32(b));
                let i = remap(self, pl, self.ram.ri32(sp));
                let k = self.f_16e40c(o, i as u32) as i32;
                let v = if k < 0 { 0 } else { ((k as u32) << 6).wrapping_add(self.ram.r32(o + 0x1c)) };
                self.set_result(regs, v);
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
                next
            }
            _ => return None,
        })
    }

    // ---- op 24: the players' records

    fn op_player(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let (rec, arg) = (self.ram.r32(a), self.ram.r32(b));
        match sub {
            // the record made anew for pad `arg` (0x12e7e8)
            0 => self.player_record_init(rec, arg),
            // a character chosen: the play data's count of its use (0x12d068)
            2 => {
                if self.ram.r32(MENU_TABLE) == 0 && !matches!(self.ram.r16(super::ram_map::GAME_MODE), 0 | 1 | 4 | 9) {
                    self.ram.w16(rec, self.ram.r16(rec) | 0x40);
                    let ch = self.ram.r16(rec + 0xa) as i16 as i32;
                    let at = (PLAY_DATA_USES as i32 + ch * 0x58) as u32;
                    self.ram.w16(at, self.ram.r16(at).wrapping_add(1));
                    self.ram.w32(PLAY_DATA_CHANGED, 1);
                }
            }
            // the player's record a's 0x12f5f8 with b
            1 => {
                let _ = arg;
                self.f_12f5f8(rec);
            }
            // (3..0xa: the game's jump table sends these back to the same instruction: no sub-op)
            _ => return None,
        }
        Some(next)
    }

    /// A player's record for pad `pad` (0x12e7e8): in when the pad is connected, the first cursor's character.
    pub(super) fn player_record_init(&mut self, r: u32, pad: u32) {
        let connected = self.ram.r16(super::ram_map::PADS + 0x40 * pad) as i16 >= 0;
        self.ram.fill(r, 0, 0x58);
        self.ram.w16(r, connected as u16);
        self.ram.w16(r + 4, pad as u16);
        self.ram.w16(r + 0xa, if pad == 0 { 0xc } else { 7 });
        self.ram.w16(r + 0x2c, 0x4b);
    }

    /// 22.0c: a string in a sprite font (0x1af1e8): the font's record (cell width, height, columns, then its glyphs)
    /// at the code offset after the operands, the string after it; the set a's image b; the position, scale, colour
    /// and draw flags popped.
    fn op_font_text(&mut self, ctx: u32, regs: u32, ip: u32) -> u32 {
        let (a, b, p) = self.operand2(ctx, regs, ip);
        let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
        let font = self.ram.r32(p).wrapping_add(base);
        let text = p + 4;
        let next = self.after_string(text);
        let sp = self.ram.r32(regs + T_SP);
        let pop = |m: &Self, k: u32| m.ram.r32(sp.wrapping_add(4 * k));
        let (pos, scale, colour, flags) = (pop(self, 0), pop(self, 1), pop(self, 2), pop(self, 3));
        self.ram.w32(regs + T_SP, sp.wrapping_add(0x10));
        let set = self.ram.r32(a);
        let tex = self.ram.r32(b).wrapping_mul(0x24).wrapping_add(self.ram.r32(set + super::texsets::R_TABLE));
        let (cw, ch, cols) = (self.ram.ri32(font), self.ram.ri32(font + 4), self.ram.ri32(font + 8));
        if cols <= 0 {
            return next;
        }
        let glyphs = font + 0xc;
        let round = |v: f32| v.round() as i32;
        let (sx, sy) = (self.ram.rf32(scale), self.ram.rf32(scale + 4));
        let z = (round(self.ram.rf32(pos + 8)) + 0xff_ffff) as u32;
        let (w, h) = (round(cw as f32 * sx), round(ch as f32 * sy));
        let screen_x = self.ram.r16(SCREEN_OFFSET) as i16 as i32;
        let screen_y = self.ram.r16(SCREEN_OFFSET + 2) as i16 as i32;
        let x0 = round(self.ram.rf32(pos)) + screen_x;
        let (mut x, mut y) = (x0, round(self.ram.rf32(pos + 4)) + screen_y);
        let mut colour = colour;
        let mut q = text;
        let mut guard = 0;
        let _ = flags;
        while self.ram.r8(q) != 0 && guard < 256 {
            guard += 1;
            let c = self.ram.r8(q);
            if c == 8 {
                colour = self.ram.r32(TEXT_COLOURS + 4 * (self.ram.r8(q + 1) as u32).wrapping_sub(0x30));
                q += 2;
                continue;
            }
            if c == b'\n' {
                x = x0;
                y += h;
                q += 1;
                continue;
            }
            let mut i = 0u32;
            while self.ram.r8(glyphs + i) != 0 && self.ram.r8(glyphs + i) != c {
                i += 1;
            }
            let (u, v) = ((i as i32 % cols) * cw, (i as i32 / cols) * ch);
            self.prim_scaled_uv(0, x, y, z, w, h, colour.to_le_bytes(), tex, [u, v, cw, ch]);
            x += w;
            q += 1;
        }
        next
    }

    // ---- op 0e: files

    /// Op 0e (0x14f68c): files loaded (0x119bf0 the name and the buffer or flags, 0x119eec with a third word,
    /// 0x11a09c / 0x11a1ac / 0x11a3c0 by name: the result each one's), and a game file's path (0x1c0b78).
    fn op_files(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // the name inline after the operands
            0 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let r = self.f_119bf0(p, self.ram.r32(a));
                self.set_result(regs, r);
                self.after_string(p)
            }
            1 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let r = self.f_119eec(p, self.ram.r32(a), self.ram.r32(b));
                self.set_result(regs, r);
                self.after_string(p)
            }
            // the program hands these the instruction's own address as the name; the string after it skipped
            2..=4 => {
                let r = match sub {
                    2 => self.f_11a09c(ip),
                    3 => self.f_11a1ac(ip),
                    _ => self.f_11a3c0(ip),
                };
                self.set_result(regs, r);
                self.after_string(ip + 4)
            }
            // the name's address in an operand
            5 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let r = self.f_119bf0(self.ram.r32(b), self.ram.r32(a));
                self.set_result(regs, r);
                next
            }
            // the name's address on the stack's top (popped)
            6 => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let r = self.f_119eec(self.ram.r32(sp), self.ram.r32(a), self.ram.r32(b));
                self.set_result(regs, r);
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(4));
                next
            }
            7..=9 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let name = self.ram.r32(a);
                let r = match sub {
                    7 => self.f_11a09c(name),
                    8 => self.f_11a1ac(name),
                    _ => self.f_11a3c0(name),
                };
                self.set_result(regs, r);
                next
            }
            // a game file's path written to the buffer a (0x1c0b78): kind b (0 common, 1 / 3 a character, 2 a stage)
            // with its number, a sub-number and a variant (popped: variant, sub-number, number), no suffix
            0xa => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (number, sub_number, variant) = (self.ram.r32(sp + 8), self.ram.r32(sp + 4), self.ram.r32(sp));
                self.f_1c0b78(self.ram.r32(a), self.ram.r32(b), number, sub_number, variant, 0x0020_cdc8);
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(0xc));
                next
            }
            _ => return None,
        })
    }

    // ---- op 23: the game's flow

    /// 23.02: the players' fighter word a (result); 23.03: the flow event a (its code kept, message 2 to every task).
    fn op_flow_event(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        match sub {
            2 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let k = self.ram.r32(a);
                let v = self.ram.r32(FIGHTERS.wrapping_add(k.wrapping_mul(4)));
                self.set_result(regs, v);
                Some(next)
            }
            3 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let code = self.ram.r32(a);
                self.ram.w32(super::ram_map::FLOW_EVENT, code);
                self.tasks_message(2);
                Some(next)
            }
            // the flow's functions on a: 0x12ac2c, 0x12ccfc (no result); 0x12b460, 0x12b168, 0x12b41c, 0x12beec,
            // 0x12c290 (the result)
            0 | 1 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let x = self.ram.r32(a);
                if sub == 0 {
                    self.f_12ac2c(x);
                } else {
                    self.f_12ccfc();
                }
                Some(next)
            }
            4..=6 | 9 | 0xa => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let x = self.ram.r32(a);
                // (0x12b460 leaves v0 as its last callee did; the port gives 0)
                let r = match sub {
                    4 => {
                        self.f_12b460();
                        0
                    }
                    5 => self.f_12b168(x),
                    6 => self.f_12b41c(x),
                    9 => self.f_12beec(),
                    _ => self.f_12c290(x),
                };
                self.set_result(regs, r);
                Some(next)
            }
            // 0x12c8f0 (a, b)
            7 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_12c8f0(self.ram.r32(a), self.ram.r32(b));
                Some(next)
            }
            // the result 0x12c908 ()
            8 => {
                let r = self.f_12c908();
                self.set_result(regs, r);
                Some(ip + 4)
            }
            _ => None,
        }
    }

    /// 22.06: a number in the UI font: its value and digits (0x80: zero padded) popped, with the position and scale;
    /// a the font, b the colour.
    fn op_number_text(&mut self, ctx: u32, regs: u32, ip: u32) -> u32 {
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let sp = self.ram.r32(regs + T_SP);
        let pop = |m: &Self, k: u32| m.ram.r32(sp.wrapping_add(4 * k));
        let (pos, scale, digits, value) = (pop(self, 0), pop(self, 1), pop(self, 2), pop(self, 3) as i32);
        self.ram.w32(regs + T_SP, sp.wrapping_add(0x10));
        let text = if digits & 0x80 != 0 { format!("{value:0width$}", width = (digits & 0x7f) as usize) } else { format!("{value:width$}", width = digits as usize) };
        let at = NUMBER_SCRATCH;
        self.ram.fill(at, 0, 32);
        self.ram.write(at, &text.as_bytes()[..text.len().min(31)]);
        let p = [self.ram.rf32(pos).trunc(), self.ram.rf32(pos + 4).trunc(), self.ram.rf32(TEXT_DEPTH)];
        let sc = [self.ram.rf32(scale), self.ram.rf32(scale + 4)];
        let (font, colour) = (self.ram.r32(a), self.ram.r32(b));
        self.draw_text(font, p, sc, colour, at);
        next
    }

    /// The pads' vibration mode (0x11f4ac): 0 off and stopped, 1 on, 2 stopped, 3 the test's.
    pub(super) fn vibration_mode(&mut self, mode: u32) {
        match mode {
            0 => self.ram.w32(VIBRATION_ON, 0),
            1 => self.ram.w32(VIBRATION_ON, 1),
            _ => {}
        }
        for k in 0..4u32 {
            let p = super::ram_map::PADS + 0x40 * k;
            match mode {
                0 | 2 => {
                    self.ram.w16(p + 0x34, 0);
                    self.ram.w8(p + 0x1c, 0);
                    self.ram.w16(p + 0x36, 0);
                    self.ram.w8(p + 0x1d, 0);
                }
                3 => {
                    self.ram.w16(p + 0x34, 0x1e);
                    self.ram.w8(p + 0x1c, 1);
                    self.ram.w16(p + 0x36, 0x1e);
                    self.ram.w8(p + 0x1d, 0x40);
                    self.ram.w32(VIBRATION_ON, 1);
                }
                _ => {}
            }
        }
    }

    // ---- op 22: the work array (sub-op 4), text (5)

    fn op_work(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        if sub == 5 || sub == 7 {
            return Some(self.op_text(ctx, regs, ip, sub == 7));
        }
        if sub == 0x16 {
            return Some(self.op_unlocks(ctx, regs, ip));
        }
        if sub == 0xc {
            return Some(self.op_font_text(ctx, regs, ip));
        }
        if sub == 6 {
            return Some(self.op_number_text(ctx, regs, ip));
        }
        if sub == 0xd {
            // a pad's vibration set (a: the pad, b, then three popped): kept as the game keeps it
            let (a, b, next) = self.operand2(ctx, regs, ip);
            let sp = self.ram.r32(regs + T_SP);
            let pop = |m: &Self, k: u32| m.ram.r32(sp.wrapping_add(4 * k));
            if self.ram.r32(VIBRATION_ON) & 1 != 0 {
                let p = super::ram_map::PADS + 0x40 * self.ram.r32(a);
                self.ram.w16(p + 0x34, self.ram.r32(b) as u16);
                self.ram.w8(p + 0x1c, pop(self, 0) as u8);
                self.ram.w16(p + 0x36, pop(self, 1) as u16);
                self.ram.w8(p + 0x1d, pop(self, 2) as u8);
            }
            self.ram.w32(regs + T_SP, sp.wrapping_add(0xc));
            return Some(next);
        }
        if sub == 0xe {
            let (a, next) = self.operand1(ctx, regs, ip);
            self.vibration_mode(self.ram.r32(a));
            return Some(next);
        }
        if sub != 4 {
            return self.op_work_more(ctx, regs, ip, sub);
        }
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let arr = self.ram.r32(WORK_ARRAY);
        let i = self.ram.r32(b);
        let at = |k: u32| arr.wrapping_add(k.wrapping_mul(4));
        let top = self.top(regs);
        match self.ram.r32(a) {
            // the array (made with b bytes when there is none)
            0 => {
                let mut p = arr;
                if p == 0 {
                    p = heap::alloc(&mut self.ram, i);
                    self.ram.fill(p, 0, i as usize);
                    self.ram.w32(WORK_ARRAY, p);
                }
                self.set_result(regs, p);
                return Some(next);
            }
            1 => {
                if arr != 0 {
                    heap::free(&mut self.ram, arr);
                    self.ram.w32(WORK_ARRAY, 0);
                }
                return Some(next);
            }
            2 if arr != 0 => self.ram.w32(at(i), top),
            3 => {
                if arr == 0 {
                    return Some(next);
                }
                let v = self.ram.r32(at(i));
                self.set_result(regs, v);
                return Some(next);
            }
            4 if arr != 0 => self.ram.w32(at(i), self.ram.r32(at(i)).wrapping_add(top)),
            5 if arr != 0 => self.ram.w32(at(i), self.ram.r32(at(i)).wrapping_sub(top)),
            6 if arr != 0 => {
                let v = self.ram.r32(at(i)).wrapping_sub(self.ram.r32(at(top)));
                self.set_result(regs, v);
            }
            7 if arr != 0 => self.ram.w32(at(i), self.ram.r32(at(top))),
            2..=7 => {}
            _ => return Some(next),
        }
        self.drop_top(regs);
        Some(next)
    }

    /// Op 22's other sub-ops (the game's handler 0x15a93c).
    fn op_work_more(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        // the last result and the result register set, the stack's top popped (the handler's common tail)
        let set_pop = |m: &mut Self, v: u32| {
            m.set_result(regs, v);
            let sp = m.ram.r32(regs + T_SP);
            m.ram.w32(regs + T_SP, sp.wrapping_add(4));
        };
        Some(match sub {
            // nothing but the operands
            3 => self.operand2(ctx, regs, ip).2,
            // the scripts' work blocks (0x20efa0, by b): a = 0 the block (made with the stack's top bytes, cleared,
            // when there is none; the result), 1 freed, 2 its word (the stack's top) = the second word (both popped),
            // 3 its word (the stack's top) read (the result)
            8 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                let slot = |m: &Self| m.ram.r32(b).wrapping_mul(4).wrapping_add(0x0020_efa0);
                match self.ram.r32(a) {
                    0 => {
                        if self.ram.r32(slot(self)) == 0 {
                            let blk = self.f_123544(0x001f_4e78, self.ram.r32(sp));
                            let at = slot(self);
                            self.ram.w32(at, blk);
                            let blk = self.ram.r32(slot(self));
                            self.f_1ebac8(blk, 0, self.ram.r32(sp));
                        }
                        let v = self.ram.r32(slot(self));
                        set_pop(self, v);
                    }
                    1 => {
                        let blk = self.ram.r32(slot(self));
                        if blk != 0 {
                            self.f_123424(0x001f_4e78, blk);
                            let at = slot(self);
                            self.ram.w32(at, 0);
                        }
                    }
                    2 => {
                        let blk = self.ram.r32(slot(self));
                        self.ram.w32(self.ram.r32(sp).wrapping_mul(4).wrapping_add(blk), self.ram.r32(sp + 4));
                        self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(8));
                    }
                    3 => {
                        let blk = self.ram.r32(slot(self));
                        let v = self.ram.r32(self.ram.r32(sp).wrapping_mul(4).wrapping_add(blk));
                        set_pop(self, v);
                    }
                    _ => {}
                }
                next
            }
            // pad b's halfword +0xa (a = 0) or +0xc (a = 1) of the pads' records at 0x1f4c30 (0x40 each)
            9 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let off = match self.ram.r32(a) {
                    0 => 0xa,
                    1 => 0xc,
                    _ => return Some(next),
                };
                let v = self.ram.r16(self.ram.r32(b).wrapping_shl(6).wrapping_add(0x001f_4c30) + off) as u32;
                self.set_result(regs, v);
                next
            }
            // the address 0x1f5288
            0xa => {
                let (_a, _b, next) = self.operand2(ctx, regs, ip);
                self.set_result(regs, 0x001f_5288);
                next
            }
            // a number in a texture set's font (0x1aefa8): set a's image b, the value and its digits (0x80: zero
            // padded; value -1: "<>") from nine words popped: position, scale, the digit spacing, three more of
            // 0x1aefa8's, the digits, the value
            0xb => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let set = self.ram.r32(a);
                let w = |m: &Self, k: u32| m.ram.r32(sp + 4 * k);
                let buf = self.libc_frame_enter(0x40);
                let (text, fmt) = (buf, buf + 0x20);
                if w(self, 8) == u32::MAX {
                    self.ram.w16(text, self.ram.r16(0x0020_ce00));
                    self.ram.w8(text + 2, self.ram.r8(0x0020_ce02));
                } else {
                    let digits = w(self, 7);
                    if digits & 0x80 != 0 {
                        self.f_1ebd30(fmt, 0x0020_cdf0, [digits & 0x7f, 0, 0, 0, 0, 0]);
                    } else {
                        self.f_1ebd30(fmt, 0x0020_cdf8, [digits, 0, 0, 0, 0, 0]);
                    }
                    self.f_1ebd30(text, fmt, [w(self, 8), 0, 0, 0, 0, 0]);
                }
                let i = self.ram.r32(b);
                let image = i.wrapping_mul(0x24).wrapping_add(self.ram.r32(set + 0x2c));
                let (w0, w1, w2, w3, w4, w5, w6) = (w(self, 0), w(self, 1), w(self, 2), w(self, 3), w(self, 4), w(self, 5), w(self, 6));
                self.f_1aefa8(self.ram.r32(set + 0x24), i, image, text, w0, w1, w2, w3, w4, w5, w6, 0xc0c0_c0c0, 0);
                self.libc_frame_leave(buf, 0x40);
                self.ram.w32(regs + T_SP, self.ram.r32(regs + T_SP).wrapping_add(0x24));
                next
            }
            // a - b / 2 (b unsigned) + the stack's top (popped)
            0xf => {
                let sp = self.ram.r32(regs + T_SP);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.ram.r32(a).wrapping_sub(self.ram.r32(b) >> 1).wrapping_add(self.ram.r32(sp));
                set_pop(self, v);
                next
            }
            // the sound library's 0x1c4754 / 0x1c47bc / 0x1c4808 (by a) on b
            0x10 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let x = self.ram.r32(b);
                match self.ram.r32(a) {
                    0 => self.f_1c4754(x),
                    1 => self.f_1c47bc(x),
                    2 => self.f_1c4808(x),
                    _ => {}
                }
                next
            }
            // the last result: the stage camera's record's flag 4 (0x1f54f4 +0x2c)
            0x11 => {
                let (_a, _b, next) = self.operand2(ctx, regs, ip);
                let v = self.ram.r32(self.ram.r32(self.ram.r32(0x001f_54f4) + 0x2c)) & 4;
                self.ram.w32(regs + T_RESULT, v);
                next
            }
            // a = 0: the sound IOP's request 0x303 (the stack's top, b), then 0x302 on its answer (0x1c9040): the
            // result, the top popped (the second call's t0 is what the first left there: 0 here)
            0x12 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                if self.ram.r32(a) != 0 {
                    return Some(next);
                }
                let sp = self.ram.r32(regs + T_SP);
                let (top, x) = (self.ram.r32(sp), self.ram.r32(b));
                let r = self.f_1c9040(0, 0, 0x303, top as u64, x as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                let r = self.f_1c9040(0, 0, 0x302, r as u64, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                set_pop(self, r);
                next
            }
            // b when a's halfword +4 is 0, else the stack's top (popped either way)
            0x13 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.ram.r32(regs + T_SP);
                let v = if self.ram.r16(self.ram.r32(a) + 4) == 0 { self.ram.r32(b) } else { self.ram.r32(sp) };
                set_pop(self, v);
                next
            }
            0x15 => self.op_debug_text(ctx, regs, ip),
            // a movie (a = 0 / 1 / 2: STR_OP / STR_END / STR_BR .PSS from the CD) played by the stream library
            // (0x1c9d8c), the sound's 0x1ce7b8 four times before and after; then 0x1ae7f0
            0x17 => {
                let (a, _b, next) = self.operand2(ctx, regs, ip);
                let name = match self.ram.r32(a) {
                    0 => Some(0x0020_0400),
                    1 => Some(0x0020_0418),
                    2 => Some(0x0020_0430),
                    _ => None,
                };
                if let Some(name) = name {
                    for _ in 0..4 {
                        self.f_1ce7b8();
                    }
                    self.f_1c9d8c(name, 0, 4);
                    for _ in 0..4 {
                        self.f_1ce7b8();
                    }
                }
                self.f_1ae7f0();
                next
            }
            _ => return None,
        })
    }

    /// 22.15 (the game's handler 0x15a93c, case 0x15): a text built in the buffer 0x20efc0 (its address in the result
    /// register): a = 0 the time b (frames) as `h"mm'ss'ff` (99"59'59'99 for 21599999); a = 1 fighter b's state
    /// letters (its flags +0x134, the other fighter's +0x138 / +0x13c, its +0x270 / +0x274); a = 2 fighter b's three
    /// flag marks; a = 3 the input history (0x20f0c0: 7 rows of 24 halfwords): b = 0 cleared, 1 the current fighter's
    /// pad state shifted in and the history drawn as the font's arrow and button glyphs (the last result 1 when the
    /// state was kept, else 0), 2 an empty column with a break shifted in.
    fn op_debug_text(&mut self, ctx: u32, regs: u32, ip: u32) -> u32 {
        const BUF: u32 = 0x0020_efc0;
        const HIST: u32 = 0x0020_f0c0;
        const FIGHTERS: u32 = 0x001f_54f8;
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let cat = |m: &mut Self, s: u32| m.f_1ebfc4(BUF, s);
        let fighter = |m: &Self, i: u32| m.ram.r32(FIGHTERS.wrapping_add(i.wrapping_mul(4)));
        // the history's rows shifted one column on (column 0 kept)
        let shift = |m: &mut Self| {
            for row in 0..7u32 {
                for col in (1..0x18u32).rev() {
                    let at = HIST + row * 0x30 + col * 2;
                    m.ram.w16(at, m.ram.r16(at - 2));
                }
            }
        };
        match self.ram.r32(a) {
            0 => {
                let v = self.ram.ri32(b);
                if v == 21_599_999 {
                    for k in 0..12 {
                        self.ram.w8(BUF + k, self.ram.r8(0x0020_03f0 + k));
                    }
                } else {
                    let h = v.wrapping_div(0x34bc0);
                    let m = v.wrapping_rem(0x34bc0).wrapping_div(0xe10);
                    let sec = v.wrapping_rem(0xe10).wrapping_div(0x3c);
                    let d = self.f_1ea918(v.wrapping_rem(0x3c) as f32);
                    let k = self.ram.r64(0x0020_0620);
                    let d = self.f_1e9550(d, k);
                    let f = self.f_1e9b80(d) as i32;
                    let clamp = |x: i32, hi: i32| {
                        if x < 0 {
                            0
                        } else if x < hi + 1 {
                            x
                        } else {
                            hi
                        }
                    };
                    let (h, m, sec, f) = (clamp(h, 99), clamp(m, 59), clamp(sec, 59), clamp(f, 99));
                    self.f_1ebd30(BUF, 0x0020_03d8, [h as u32, m as u32, sec as u32, f as u32, 0, 0]);
                }
            }
            1 => {
                let i = self.ram.r32(b);
                let me = fighter(self, i);
                let s1 = self.ram.r32(me + 0x134);
                let other = fighter(self, i ^ 1);
                let (s0, s2) = (self.ram.r32(other + 0x138), self.ram.r32(other + 0x13c));
                self.ram.w8(BUF, self.ram.r8(0x0020_ce08));
                let first = if s1 & 0x200 != 0 {
                    0x0020_ce10
                } else if s1 & 0x400 != 0 {
                    0x0020_ce18
                } else if s1 & 2 != 0 {
                    0x0020_ce20
                } else if s1 & 0x1000_0000 != 0 {
                    0x0020_ce28
                } else {
                    0x0020_ce30
                };
                cat(self, first);
                let second = if s0 & 0x800 != 0 {
                    0x0020_ce20
                } else if s0 & 0x1000 != 0 {
                    0x0020_ce38
                } else if s0 & 0x2000 != 0 {
                    0x0020_ce28
                } else if s0 & 0x4000 != 0 {
                    0x0020_ce40
                } else if s0 & 0x8000 != 0 {
                    0x0020_ce48
                } else if s0 & 0x1_0000 != 0 {
                    0x0020_ce18
                } else if s0 & 0x100_0000 != 0 {
                    0x0020_ce50
                } else if s0 & 0x80_0000 != 0 {
                    0x0020_ce58
                } else {
                    0x0020_ce30
                };
                cat(self, second);
                let third = if (s1 as i32) < 0 && self.ram.r32(fighter(self, self.ram.r32(b)) + 0x274) != 0 {
                    0x0020_ce60
                } else if s1 & 0x4000_0000 != 0 {
                    0x0020_ce68
                } else {
                    0x0020_ce30
                };
                cat(self, third);
                cat(self, if s2 & 0x10 != 0 { 0x0020_ce70 } else { 0x0020_ce30 });
                let f = fighter(self, self.ram.r32(b));
                let last = if self.ram.r32(f + 0x270) == 0 || self.ram.r32(f + 0x274) != 0 { 0x0020_ce30 } else { 0x0020_ce68 };
                cat(self, last);
            }
            2 => {
                let s0 = self.ram.r32(fighter(self, self.ram.r32(b)) + 0x134);
                self.ram.w8(BUF, self.ram.r8(0x0020_ce08));
                cat(self, if s0 & 0x100 != 0 { 0x0020_ce78 } else { 0x0020_ce80 });
                cat(self, if s0 & 0x80 != 0 { 0x0020_ce88 } else { 0x0020_ce80 });
                cat(self, if s0 & 0x40 != 0 { 0x0020_ce90 } else { 0x0020_ce80 });
            }
            3 => match self.ram.r32(b) {
                0 => {
                    for row in 0..7u32 {
                        self.f_1ebac8(HIST + row * 0x30, 0, 0x30);
                    }
                }
                1 => {
                    self.ram.w8(BUF, self.ram.r8(0x0020_ce08));
                    let idx = (self.ram.ri32(fighter(self, 0)) >> 1) as u32 & 1;
                    let still = |m: &Self| {
                        let f = fighter(m, idx);
                        m.ram.r16(f + 0x370) & 0xf0f8 == 0 && m.ram.r16(f + 0x36e) & 0xf000 == m.ram.r16(f + 0x36c) & 0xf000
                    };
                    if still(self) {
                        self.ram.w32(regs + T_RESULT, 0);
                    } else {
                        shift(self);
                        if still(self) {
                            for row in 0..6u32 {
                                self.ram.w16(HIST + row * 0x30, 0);
                            }
                        } else {
                            let pad = self.ram.r16(idx.wrapping_shl(6).wrapping_add(0x001f_4c30) + 0xa) & 0xf000;
                            self.ram.w16(HIST, pad);
                            let f = fighter(self, idx);
                            self.ram.w16(HIST + 0x30, self.ram.r16(f + 0x370) & 0x80);
                            self.ram.w16(HIST + 0x60, self.ram.r16(f + 0x370) & 0x40);
                            self.ram.w16(HIST + 0x90, self.ram.r16(f + 0x370) & 0x20);
                            let v = self.ram.r16(f + 0x370);
                            self.ram.w16(HIST + 0xc0, if v & 8 != 0 { v & 0x18 } else { 0 });
                        }
                        self.ram.w16(HIST + 0x120, 0);
                        self.ram.w32(regs + T_RESULT, 1);
                    }
                    for col in (0..0x18u32).rev() {
                        for row in 0..6u32 {
                            if self.f_1ec4d8(BUF) >= 0xf4 {
                                continue;
                            }
                            let v = self.ram.r16(HIST + row * 0x30 + col * 2);
                            let glyph = if v & 0x80 != 0 {
                                Some(0x0020_ce98)
                            } else if v & 0x40 != 0 {
                                Some(0x0020_cea0)
                            } else if v & 0x20 != 0 {
                                Some(0x0020_cea8)
                            } else if v & 0x18 != 0 {
                                Some(0x0020_ceb0)
                            } else if v & 0x3000 == 0x3000 {
                                Some(0x0020_ceb8)
                            } else if v & 0x6000 == 0x6000 {
                                Some(0x0020_cec0)
                            } else if v & 0xc000 == 0xc000 {
                                Some(0x0020_cec8)
                            } else if v & 0x9000 == 0x9000 {
                                Some(0x0020_ced0)
                            } else if v & 0x1000 != 0 {
                                Some(0x0020_ced8)
                            } else if v & 0x4000 != 0 {
                                Some(0x0020_cee0)
                            } else if v & 0x8000 != 0 {
                                Some(0x0020_cee8)
                            } else if v & 0x2000 != 0 {
                                Some(0x0020_cef0)
                            } else {
                                None
                            };
                            if let Some(g) = glyph {
                                cat(self, g);
                            }
                        }
                        if self.ram.r16(HIST + 0x120 + col * 2) != 0 {
                            cat(self, 0x0020_cef8);
                        }
                    }
                    if self.f_1ec4d8(BUF) >= 0x19 {
                        let n = self.f_1ec4d8(BUF);
                        self.f_1eb9c4(BUF, n.wrapping_add(BUF - 0x18), 0x18);
                        self.ram.w8(BUF + 0x18, 0);
                    }
                }
                2 => {
                    shift(self);
                    for row in 0..6u32 {
                        self.ram.w16(HIST + row * 0x30, 0);
                    }
                    self.ram.w16(HIST + 0x120, 1);
                }
                _ => {}
            },
            _ => {}
        }
        self.ram.w32(regs + super::vm::T_R19, BUF);
        next
    }
}
