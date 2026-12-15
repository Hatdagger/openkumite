//! The fight's script ops (engine addition): the handlers of ops 12, 14, 16 (the rest of), 18 (the rest of), 1a,
//! 25, 26 (the rest of), 27, 28, 29 and 2b as the program's VM runs them (their operands decoded as the program's
//! 0x14a218 / 0x14a3a4 do, `vm::operand1` / `operand2`), calling the program's fight code (`prog`).
//!
//! Each handler is the game's C function ported from its machine code: a switch on the sub-op byte, the operands'
//! addresses, the inline words after them, the thread's stack (popped where the game pops it), the calls with the
//! registers the game sets. A register the game leaves unset before a call (a leftover of an earlier call) is passed
//! as 0. A sub-op the game's jump table sends to its default (the instruction pointer given back unchanged, which
//! would hang the thread) is `None`.
//!
//! State: none (the game's memory; the game's stack locals live in `LOCALS`)

use super::ops::PRIM_BITS;
use super::vm::{T_R19, T_RESULT, T_SP};
use super::Machine;

/// A place for the handlers' stack locals the game passes by address (vectors, colours): 0x100 bytes at the pool's
/// end, below the other scratch places.
const LOCALS: u32 = 0x01ed_fc00;
/// The collision's shape records (0x18 bytes each, op 12).
const SHAPES: u32 = 0x001f_5090;
/// The world matrix a collision shape is attached to when its joint is negative (op 12).
const WORLD_LINK: u32 = 0x001f_41c0;
/// The op handlers' table: the dispatcher's s2 when it calls a handler (op 1a.06 reads it as its object).
const OP_TABLE: u32 = 0x001f_64a0;
/// The 2D drawing's state block (op 16): 0x78 the draw flags (64-bit with 0x7c), 0x08 the position (with 0x0c),
/// 0x80 the size (with 0x84), 0x88 / 0x90 two more pairs, 0x68 the colours (4 words), 0x20 / 0x30 the vertices
/// (16 bytes each), 0x18 / 0x1c two floats, 0x98 the depth, 0xa8 / 0xac / 0xb0 / 0xb4 the texture pointers.
const DRAW: u32 = 0x001f_4d70;
/// A flags word of the 2D drawing (bit 3, op 16.14 / 16.15).
const DRAW_MODE: u32 = 0x001f_4320;
/// The 2D drawing's matrices (op 16.55 / 16.56, op 18.07).
const DRAW_MATRIX: u32 = 0x001f_4760;
/// The lights' matrices and the fog vector (op 18).
const LIGHT_MATRIX: u32 = 0x001f_47a0;
const FOG_MATRIX: u32 = 0x001f_47e0;
const FOG: u32 = 0x001f_4810;
/// The camera's matrix block the fighters' look-at ops use (op 28.09 / 28.0a).
const CAMERA: u32 = 0x001f_4550;
/// The two angle scales of op 28.07 / 28.08 (floats of the program's small data).
const ANGLE_SCALE_A: u32 = 0x0020_c0b8;
const ANGLE_SCALE_B: u32 = 0x0020_c0bc;

/// A word loaded with `lw` into a 64-bit register: sign-extended.
fn sx(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// A byte as the game makes it a colour channel: its value over 255.
fn unit(b: u8) -> f32 {
    b as i32 as f32 / 255.0
}

/// The game's 16-bit inline value (-1 / 256 * 100, or -300 for 1) as a speed: (v / 256 * 100) * 0.5 through the
/// C library's doubles.
fn speed(v: i16) -> f32 {
    if v == 1 {
        -300.0
    } else {
        let f = v as i32 as f32 * 0.003_906_25 * 100.0;
        (f as f64 * 0.5) as f32
    }
}

#[allow(unused_variables)]
impl Machine {
    /// A call by address to a program function whose generated signature does not fit what the handler passes or
    /// uses (a result the signature lacks, a function with no stub yet): its v0 (or f0's bits), 0 when none.
    pub(super) fn call_prog(&mut self, addr: u32, a: [u32; 8], f: [f32; 8]) -> u32 {
        match self.prog_call(addr, a, f) {
            Some(v) => v,
            None => {
                self.not_ported(addr);
                0
            }
        }
    }

    fn sp(&self, regs: u32) -> u32 {
        self.ram.r32(regs + T_SP)
    }

    fn pop_bytes(&mut self, regs: u32, n: u32) {
        let sp = self.sp(regs);
        self.ram.w32(regs + T_SP, sp.wrapping_add(n));
    }

    /// The program's code base of the script `ctx` runs (its task data's 0x5c).
    fn script_base(&self, ctx: u32) -> u32 {
        self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c)
    }

    /// The 64-bit pair the program loads as `lwu lo / lw hi; dsll32; or` from `DRAW + lo`.
    fn draw_pair(&self, lo: u32) -> u64 {
        (self.ram.r32(DRAW + lo + 4) as u64) << 32 | self.ram.r32(DRAW + lo) as u64
    }

    // ---- op 12: the collision shapes (0x1511a0)

    /// A collision shape's matrix: the world's for a negative joint, else the model object's joint matrix (0 none).
    fn shape_link(&mut self, obj: u32, joint: i16) -> (u32, i32) {
        if joint < 0 {
            return (WORLD_LINK, -1);
        }
        let k = self.f_16e40c(obj, joint as i32 as u32) as i32;
        if k < 0 {
            (0, k)
        } else {
            ((k as u32).wrapping_mul(0x40).wrapping_add(self.ram.r32(obj + 0x1c)), k)
        }
    }

    /// The sphere shape at `s` from the record at `p` (centre x y z, radius), attached to `link`.
    fn shape_sphere(&mut self, s: u32, p: u32, link: u32) -> u32 {
        let (x, y, z, r) = (self.ram.rf32(p + 4), self.ram.rf32(p + 8), self.ram.rf32(p + 0xc), self.ram.rf32(p + 0x10));
        let words = [self.ram.r32(p + 4), self.ram.r32(p + 8), self.ram.r32(p + 0xc), self.ram.r32(p + 0x10)];
        self.ram.w32(s, 4);
        if r == 0.0 {
            self.ram.w32(s, 0x404);
        }
        let flag = if x == y { z != 1.0 } else { z != 0.0 };
        if flag {
            self.ram.w32(s, self.ram.r32(s) | 0x800);
        }
        if link != 0 {
            self.ram.w32(s + 4, link);
        }
        for (k, w) in words.iter().enumerate() {
            self.ram.w32(s + 0x20 + 4 * k as u32, *w);
        }
        if link == 0 {
            self.ram.w32(s, self.ram.r32(s) | 2);
        }
        self.ram.w32(s, self.ram.r32(s) | 1);
        self.ram.w32(s + 8, self.ram.ri16(p + 2) as i32 as u32);
        p + 0x14
    }

    /// The capsule shape at `s` from the record at `p` (two points, a radius), attached to `link`.
    fn shape_capsule(&mut self, s: u32, p: u32, link: u32) -> u32 {
        let w = |m: &Self, o: u32| m.ram.r32(p + o);
        let (a, b, c, d, e, f, g) = (w(self, 4), w(self, 8), w(self, 0xc), w(self, 0x10), w(self, 0x14), w(self, 0x18), w(self, 0x20));
        self.ram.w32(s, 8);
        if link != 0 {
            self.ram.w32(s + 4, link);
            self.ram.w32(s + 0xc, link);
        }
        for (o, v) in [(0x20, a), (0x24, b), (0x28, c), (0x30, d), (0x34, e), (0x38, f), (0x2c, g)] {
            self.ram.w32(s + o, v);
        }
        if link == 0 {
            self.ram.w32(s, self.ram.r32(s) | 2);
        }
        self.ram.w32(s, self.ram.r32(s) | 1);
        self.ram.w32(s + 8, self.ram.ri16(p + 2) as i32 as u32);
        p + 0x24
    }

    /// The box shape at `s` from the record at `p` (flags | `kind`, two corners), attached to `link`.
    fn shape_box(&mut self, s: u32, p: u32, link: u32, kind: u32) -> u32 {
        let w = |m: &Self, o: u32| m.ram.r32(p + o);
        let (a, b, c, d, e, f) = (w(self, 4), w(self, 8), w(self, 0xc), w(self, 0x10), w(self, 0x14), w(self, 0x18));
        self.ram.w32(s, w(self, 0x1c) | kind);
        if link != 0 {
            self.ram.w32(s + 4, link);
        }
        for (o, v) in [(0x20, a), (0x24, b), (0x28, c), (0x30, d), (0x34, e), (0x38, f)] {
            self.ram.w32(s + o, v);
        }
        if link == 0 {
            self.ram.w32(s, self.ram.r32(s) | 2);
        }
        self.ram.w32(s, self.ram.r32(s) | 1);
        self.ram.w32(s + 8, self.ram.ri16(p + 2) as i32 as u32);
        p + 0x20
    }

    /// Op 12: the collision shapes (0x1511a0): shape sets made / ended / tested against the shape records at
    /// 0x1f5090, a set's shapes (64 bytes each at its 0x3c) filled from the inline records, attached to a model
    /// object's joint matrices.
    pub(super) fn op_collide(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            0 | 1 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let rec = self.ram.r32(b).wrapping_mul(0x18).wrapping_add(SHAPES);
                let v = if sub == 0 { self.f_125cdc(self.ram.r32(a), rec) } else { self.f_125ba8(self.ram.r32(a), rec) };
                self.set_result(regs, v);
                next
            }
            2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let s = self.ram.r32(a);
                if s != 0 {
                    let rec = self.ram.r32(b).wrapping_mul(0x18).wrapping_add(SHAPES);
                    self.f_125e14(s, rec);
                }
                next
            }
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let rec = self.ram.r32(b).wrapping_mul(0x18).wrapping_add(SHAPES);
                self.f_126100(self.ram.r32(a), rec);
                next
            }
            // a shape of set a attached to model object b's joint (the record's second half-word)
            4..=7 | 0x17 | 0x18 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let obj = self.ram.r32(b);
                let joint = self.ram.ri16(p + 2);
                let s = ((self.ram.ri16(p) as i32 as u32) << 6).wrapping_add(self.ram.r32(self.ram.r32(a) + 0x3c));
                let (link, k) = self.shape_link(obj, joint);
                match sub {
                    4 => self.shape_sphere(s, p, link),
                    5 => self.shape_capsule(s, p, link),
                    6 => self.shape_box(s, p, link, 0x10),
                    7 => self.shape_box(s, p, link, 0x20),
                    _ => {
                        // the shape's corners from the joint's bounds (the model's 0x90-byte joint records)
                        let bounds = if k >= 0 { (k as u32).wrapping_mul(0x90).wrapping_add(self.ram.r32(self.ram.r32(self.ram.r32(obj + 0x10) + 0x1c) + 0x18)) } else { 0 };
                        let kind = if sub == 0x17 { 0x10 } else { 0x20 };
                        self.ram.w32(s, self.ram.r32(p + 4) | kind);
                        self.ram.w32(s + 4, link);
                        if bounds != 0 {
                            self.ram.copy(s + 0x20, bounds + 0x60, 16);
                            self.ram.copy(s + 0x30, bounds + 0x70, 16);
                            if sub == 0x17 && self.ram.rf32(s + 0x34) < 0.0 {
                                self.ram.wf32(s + 0x34, 0.0);
                            }
                        }
                        if link == 0 {
                            self.ram.w32(s, self.ram.r32(s) | 2);
                        }
                        self.ram.w32(s, self.ram.r32(s) | 1);
                        self.ram.w32(s + 8, joint as i32 as u32);
                        p + 8
                    }
                }
            }
            8 | 9 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.f_125e60(self.ram.r32(a), (sub == 8) as u32);
                next
            }
            // shape b of set a off (unless it is none of the kinds), on
            0xa | 0xb => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let s = (self.ram.r32(b) << 6).wrapping_add(self.ram.r32(self.ram.r32(a) + 0x3c));
                let v = self.ram.r32(s);
                if sub == 0xa {
                    if v & 0x3c != 0 {
                        self.ram.w32(s, v & !1);
                    }
                } else {
                    self.ram.w32(s, v | 1);
                }
                next
            }
            0xc => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let rec = self.ram.r32(sp).wrapping_mul(0x18).wrapping_add(SHAPES);
                self.f_1264fc(self.ram.r32(a), self.ram.r32(b), self.ram.r32(sp + 4), rec);
                self.pop_bytes(regs, 8);
                next
            }
            0xd => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let rec = self.ram.r32(sp).wrapping_mul(0x18).wrapping_add(SHAPES);
                let v = self.f_126fd8(self.ram.r32(a), self.ram.r32(b), self.ram.r32(sp + 8), self.ram.r32(sp + 4), rec);
                self.set_result(regs, v);
                self.pop_bytes(regs, 0xc);
                next
            }
            // a float of the shape records (r19 the float, the result truncated)
            0xe..=0x11 => {
                let (f, next) = if sub < 0x10 {
                    let (a, next) = self.operand1(ctx, regs, ip);
                    let rec = self.ram.r32(a).wrapping_mul(0x18).wrapping_add(SHAPES);
                    let f = if sub == 0xe {
                        self.f_126900(rec)
                    } else {
                        // 0x12698c's generated signature lacks its f0 result
                        f32::from_bits(self.call_prog(0x12698c, [rec, 0, 0, 0, 0, 0, 0, 0], [0.0; 8]))
                    };
                    (f, next)
                } else {
                    let (a, b, next) = self.operand2(ctx, regs, ip);
                    let rec = self.ram.r32(b).wrapping_mul(0x18).wrapping_add(SHAPES);
                    let f = if sub == 0x10 {
                        // 0x126a7c's generated signature lacks its f0 result
                        f32::from_bits(self.call_prog(0x126a7c, [a, rec, 0, 0, 0, 0, 0, 0], [0.0; 8]))
                    } else {
                        self.f_126b94(a, rec)
                    };
                    (f, next)
                };
                self.ram.wf32(regs + T_R19, f);
                self.ram.wi32(regs + T_RESULT, f as i32);
                next
            }
            0x12 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_125f58(self.ram.r32(a), self.ram.r32(b));
                next
            }
            // a shape of set a attached to the matrix b directly
            0x13..=0x16 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let link = self.ram.r32(b);
                let s = ((self.ram.ri16(p) as i32 as u32) << 6).wrapping_add(self.ram.r32(self.ram.r32(a) + 0x3c));
                match sub {
                    0x13 => self.shape_sphere(s, p, link),
                    0x14 => self.shape_capsule(s, p, link),
                    0x15 => self.shape_box(s, p, link, 0x10),
                    _ => self.shape_box(s, p, link, 0x20),
                }
            }
            _ => return None,
        })
    }

    // ---- op 14: sound (0x151f28)

    /// Op 14 (0x151f28): the sound: effects started / stopped through 0x1c5128, the music and voice calls.
    pub(super) fn op_14(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            0 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.f_1c5128(0x103, self.ram.r32(a));
                self.f_1c5128(0x100, self.ram.r32(a));
                next
            }
            1 => {
                self.f_1c4e64();
                ip + 4
            }
            2 => {
                self.f_1c4f14();
                ip + 4
            }
            3 => {
                self.f_1c4edc();
                ip + 4
            }
            4 => {
                self.f_1c4ef8();
                ip + 4
            }
            // (0x300, a, 0x7f00, b): b the delay in frames
            5 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_1c5128_4(0x300, self.ram.r32(a), 0x7f00, self.ram.r32(b));
                next
            }
            6 => {
                self.f_1c5128(0x303, u32::MAX);
                ip + 4
            }
            7 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                // 0x1c4924's generated signature lacks its result
                let v = self.call_prog(0x1c4924, [self.ram.r32(a), 0, 0, 0, 0, 0, 0, 0], [0.0; 8]);
                self.set_result(regs, v);
                next
            }
            8 | 9 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let n = self.ram.r32(b).wrapping_add(if sub == 9 { 2 } else { 0 });
                // 0x1c467c's generated signature lacks its result
                let v = self.call_prog(0x1c467c, [self.ram.r32(a), n, 0, 0, 0, 0, 0, 0], [0.0; 8]);
                self.set_result(regs, v);
                next
            }
            0xa => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.f_1c5128_4(0x303, self.ram.r32(a), 0x7f00, self.ram.r32(b));
                self.set_result(regs, v);
                next
            }
            0xb => {
                self.f_1c4830();
                ip + 4
            }
            0xc => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.f_1c4878(self.ram.r32(a), self.ram.r32(b), self.ram.r32(sp + 4), self.ram.r32(sp));
                self.set_result(regs, v);
                self.pop_bytes(regs, 8);
                next
            }
            0xd => {
                self.f_1c484c();
                ip + 4
            }
            _ => return None,
        })
    }

    // ---- op 16: the 2D drawing's state (0x1522fc)

    /// Op 16's sub-ops `ops::op_gs` does not have (0x1522fc): the 2D drawing's state block at 0x1f4d70 set from
    /// the operands and the stack, and the program's 2D primitives drawn from it.
    pub(super) fn op_gs_more(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        Some(match sub {
            0 => {
                self.f_11ccd4();
                ip + 4
            }
            1 => {
                self.f_11cc80();
                ip + 4
            }
            4 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_111af0(sx(r(self, a)), r(self, b), sx(r(self, sp)));
                self.pop_bytes(regs, 4);
                next
            }
            5 | 0x11 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let args = (r(self, a), self.ram.r8(b) as u32, self.ram.r8(sp + 4) as u32, self.ram.r8(sp) as u32);
                if sub == 5 {
                    self.f_111e68(args.0, args.1, args.2, args.3);
                } else {
                    self.f_113e10(args.0, args.1, args.2, args.3);
                }
                self.pop_bytes(regs, 8);
                next
            }
            6 => {
                self.f_1121b4();
                ip + 4
            }
            7 | 9 | 0xa | 0xb => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = sx(r(self, a));
                match sub {
                    7 => self.f_112714(v),
                    9 => self.f_1129bc(v),
                    0xa => self.f_112f24(v),
                    _ => self.f_11320c(v),
                }
                next
            }
            8 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_112c74(r(self, a), sx(r(self, b)));
                next
            }
            0xc => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = r(self, a);
                self.f_1137d4(self.ram.r8(o + 0x10) as u32, self.ram.r8(o + 0x11) as u32, self.ram.r8(o + 0x12) as u32);
                next
            }
            0xd => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.f_1137d4(self.ram.r8(a) as u32, self.ram.r8(a + 1) as u32, self.ram.r8(a + 2) as u32);
                next
            }
            0xe => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_113a94(r(self, a), r(self, sp), self.ram.rf32(b), self.ram.rf32(sp + 4));
                self.pop_bytes(regs, 8);
                next
            }
            0xf => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_113b3c(r(self, a), self.ram.rf32(b), self.ram.rf32(sp));
                self.pop_bytes(regs, 4);
                next
            }
            0x10 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_113dbc(r(self, a), 0, 0, 0, self.ram.rf32(b));
                next
            }
            0x12 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_113e20(r(self, a), b, sp);
                self.pop_bytes(regs, 4);
                next
            }
            0x13 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_113e34(r(self, a), b);
                next
            }
            // the depth test off / on (the mode's bit 3, the PRIM bits' 0x200)
            0x14 => {
                self.ram.w32(DRAW_MODE, self.ram.r32(DRAW_MODE) & !8);
                self.ram.w64(PRIM_BITS, self.ram.r64(PRIM_BITS) | 0x200);
                ip + 4
            }
            0x15 => {
                self.ram.w32(DRAW_MODE, self.ram.r32(DRAW_MODE) | 8);
                self.ram.w64(PRIM_BITS, self.ram.r64(PRIM_BITS) & !0x200);
                ip + 4
            }
            // the state block's pairs: the flags, the position, the size (relative to the position / absolute),
            // two more pairs
            0x20..=0x25 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (r(self, a), r(self, b));
                let (o, x, y) = match sub {
                    0x20 => (0x78, x, y),
                    0x21 => (0x08, x, y),
                    0x22 => (0x80, x.wrapping_sub(r(self, DRAW + 8)), y.wrapping_sub(r(self, DRAW + 0xc))),
                    0x23 => (0x80, x, y),
                    0x24 => (0x88, x, y),
                    _ => (0x90, x, y),
                };
                self.ram.w32(DRAW + o, x);
                self.ram.w32(DRAW + o + 4, y);
                next
            }
            // colour (byte 2) of the state block
            0x26 => {
                let c = self.ram.ri8(ip + 2) as i32;
                let (a, next) = self.operand1(ctx, regs, ip);
                self.ram.w32(DRAW.wrapping_add((c << 2) as u32) + 0x68, r(self, a));
                next
            }
            // vertex (byte 2) of the state block (16 bytes)
            0x27 => {
                let c = self.ram.ri8(ip + 2) as i32;
                let (a, next) = self.operand1(ctx, regs, ip);
                self.ram.copy(((c << 4) as u32).wrapping_add(DRAW + 0x20), a, 16);
                next
            }
            // the texture record made in the state block: its size a, b; its place and flags on the stack
            0x28 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.ram.w32(DRAW + 0xac, DRAW + 0xb4);
                self.ram.w32(DRAW + 0xb4, 0);
                self.ram.w16(DRAW + 0xd0, self.ram.r16(a));
                self.ram.w16(DRAW + 0xd2, self.ram.r16(b));
                self.ram.w16(DRAW + 0xd4, self.ram.r16(sp + 8));
                self.ram.w8(DRAW + 0xd6, self.ram.r8(sp + 4));
                self.ram.w8(DRAW + 0xd7, self.ram.r8(sp));
                self.pop_bytes(regs, 0xc);
                next
            }
            0x29 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.ram.w32(DRAW + 0xb4, DRAW + 0xd8);
                self.ram.w16(DRAW + 0xde, self.ram.r16(a));
                self.ram.w16(DRAW + 0xe0, self.ram.r16(b));
                next
            }
            // texture set a's image b as the texture
            0x2a => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let t = r(self, b).wrapping_mul(0x24).wrapping_add(r(self, r(self, a) + 0x2c));
                self.ram.w32(DRAW + 0xac, t);
                next
            }
            0x2b => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.ram.w32(DRAW + 0x18, r(self, a));
                self.ram.w32(DRAW + 0x1c, r(self, b));
                next
            }
            0x2c => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.ram.wf32(DRAW + 0xa8, r(self, a) as i32 as f32);
                next
            }
            0x2d => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.ram.w32(DRAW + 0x98, r(self, a));
                next
            }
            // the primitives drawn from the state block
            0x40 => {
                self.f_1143f8(self.draw_pair(0x78), self.draw_pair(8), 0, r(self, DRAW + 0x68));
                ip + 4
            }
            0x41 => {
                self.f_114754(self.draw_pair(0x78), self.draw_pair(8), self.draw_pair(0x80), r(self, DRAW + 0x68));
                ip + 4
            }
            0x42 => {
                self.f_114ae8(self.draw_pair(0x78), self.draw_pair(8), self.draw_pair(0x80), self.draw_pair(0x68));
                ip + 4
            }
            0x43 => {
                self.f_114eb8(self.draw_pair(0x78), self.draw_pair(8), self.draw_pair(0x80), r(self, DRAW + 0x68));
                ip + 4
            }
            0x44 => {
                self.ram.w32(DRAW + 0xb0, DRAW + 0x68);
                self.f_115280(self.draw_pair(0x78), self.draw_pair(8), self.draw_pair(0x80));
                ip + 4
            }
            0x45 => {
                self.f_1156c0(self.draw_pair(0x78), self.draw_pair(8), self.draw_pair(0x80), r(self, DRAW + 0x68));
                ip + 4
            }
            0x46 => {
                if r(self, DRAW + 0x78) & 0x4080 != 0 {
                    self.f_11630c(self.draw_pair(0x78), self.draw_pair(8), self.draw_pair(0x80), sx(r(self, DRAW + 0x68)));
                } else {
                    self.f_115ce8(self.draw_pair(0x78), self.draw_pair(8), self.draw_pair(0x80), r(self, DRAW + 0x68));
                }
                ip + 4
            }
            0x47 => {
                self.f_116c0c(self.draw_pair(0x78), self.draw_pair(8), self.draw_pair(0x80), r(self, DRAW + 0x68));
                ip + 4
            }
            0x48 => {
                self.f_116fa0(self.draw_pair(0x78), self.draw_pair(8) as u32, self.draw_pair(0x80), sx(r(self, DRAW + 0x68)));
                ip + 4
            }
            0x49 => {
                self.f_117290(self.draw_pair(0x78) as u32, DRAW + 0x20, DRAW + 0x30, r(self, DRAW + 0x68));
                ip + 4
            }
            0x4a | 0x4c => ip + 4,
            0x4b => {
                self.f_117ac4(self.draw_pair(0x78) as u32, DRAW + 0x20, DRAW + 0x30, self.draw_pair(0x68) as u32);
                ip + 4
            }
            0x4d => {
                if r(self, DRAW + 0x78) & 0x4080 != 0 {
                    self.f_118688(self.draw_pair(0x78) as u32 as i32 as i64 as u64, DRAW + 0x20, 0, r(self, DRAW + 0x68));
                } else {
                    self.f_117f38(self.draw_pair(0x78), DRAW + 0x20, 0, r(self, DRAW + 0x68));
                }
                ip + 4
            }
            0x4e => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_11900c(self.draw_pair(0x78) as u32, a, self.ram.rf32(b));
                next
            }
            // f12 is the game's s3 at the call, a register this handler never sets (the dispatcher's): 0 here
            0x4f => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_119148(self.draw_pair(0x78) as u32, a, r(self, sp), 0.0);
                self.pop_bytes(regs, 4);
                next
            }
            0x50 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_119278(self.draw_pair(0x78) as u32, a, b, sp + 4, r(self, sp));
                self.pop_bytes(regs, 8);
                next
            }
            0x51 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_119510(self.draw_pair(0x78) as u32, a, r(self, sp), self.ram.rf32(b));
                self.pop_bytes(regs, 4);
                next
            }
            0x52 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_11978c(self.draw_pair(0x78) as u32, a, r(self, b), r(self, sp));
                self.pop_bytes(regs, 4);
                next
            }
            0x53 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_17a040(a, self.ram.rf32(b), self.ram.rf32(sp));
                self.pop_bytes(regs, 4);
                next
            }
            0x54 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_17a508(r(self, a), r(self, b), r(self, sp));
                self.pop_bytes(regs, 4);
                next
            }
            0x55 => {
                self.f_107804(DRAW_MATRIX);
                ip + 4
            }
            0x56 => {
                self.f_10792c(DRAW_MATRIX);
                ip + 4
            }
            _ => return None,
        })
    }

    // ---- op 18: the screen (0x1530e8)

    /// Op 18's sub-ops `ops::op_screen` does not have (0x1530e8): the lights (directions, colours from bytes over
    /// 255, the ambient), the light and fog matrices, the 2D drawing's colour.
    pub(super) fn op_screen_more(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        Some(match sub {
            // light (byte 2) of the light set a: its angles on the stack (f12: a register the game does not set)
            0 => {
                let c = self.ram.ri8(ip + 2) as i32;
                let sp = self.sp(regs);
                let (a, next) = self.operand1(ctx, regs, ip);
                self.f_121170(r(self, a).wrapping_add((c << 4) as u32), r(self, sp + 4), r(self, sp), 0.0);
                self.pop_bytes(regs, 8);
                next
            }
            // light (byte 2)'s direction from the stack's 16 bytes
            1 => {
                let c = self.ram.ri8(ip + 2) as i32;
                let sp = self.sp(regs);
                let (a, next) = self.operand1(ctx, regs, ip);
                self.ram.copy(((c << 4) as u32).wrapping_add(r(self, a)), sp, 16);
                self.pop_bytes(regs, 4);
                next
            }
            // light (byte 2)'s colour (0x50) / the second colour (0x80) from the stack's four bytes
            2 | 5 => {
                let c = self.ram.ri8(ip + 2) as i32;
                let sp = self.sp(regs);
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = if sub == 2 { 0x50 } else { 0x80 };
                let at = r(self, a).wrapping_add((c << 4) as u32) + o;
                for k in 0..4 {
                    self.ram.wf32(at + 4 * k, unit(self.ram.r8(sp + k)));
                }
                self.pop_bytes(regs, 4);
                next
            }
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_113e10(r(self, a), self.ram.r8(b) as u32, self.ram.r8(b + 1) as u32, self.ram.r8(b + 2) as u32);
                next
            }
            4 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_113b3c(r(self, a), self.ram.rf32(b), self.ram.rf32(sp));
                self.pop_bytes(regs, 4);
                next
            }
            // the light set a made current for the 2D drawing b: the matrices from its directions and colours
            7 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (l, d) = (r(self, a), r(self, b));
                self.f_1d7a20(DRAW_MATRIX, l, l + 0x10, l + 0x20);
                self.f_113e34(d, DRAW_MATRIX);
                let amb = (r(self, sp) << 4).wrapping_add(0x80).wrapping_add(l);
                self.f_1d7ae0(LIGHT_MATRIX, l + 0x50, l + 0x60, l + 0x70, amb);
                self.pop_bytes(regs, 4);
                next
            }
            // the light matrix with no lights and the ambient colour a's bytes over 255
            8 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                for k in 0..4 {
                    self.ram.wf32(LOCALS + 0x10 + 4 * k, unit(self.ram.r8(a + k)));
                }
                for k in 0..4 {
                    self.ram.w32(LOCALS + 4 * k, 0);
                }
                self.f_1d7ae0(LIGHT_MATRIX, LOCALS, LOCALS, LOCALS, LOCALS + 0x10);
                next
            }
            // the light matrix with no lights and light set a's second colour b as the ambient
            9 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let l = r(self, a);
                for k in 0..4 {
                    self.ram.w32(LOCALS + 0x20 + 4 * k, 0);
                }
                let amb = (r(self, b) << 4).wrapping_add(0x80).wrapping_add(l);
                self.f_1d7ae0(LIGHT_MATRIX, LOCALS + 0x20, LOCALS + 0x20, LOCALS + 0x20, amb);
                next
            }
            // the fog matrix from light set a's direction b, the fog's near from the stack (popped)
            0xa => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let dir = r(self, a).wrapping_add(r(self, b) << 4);
                self.f_1d7c50(FOG_MATRIX, dir, 0, 0, 0, 0.0, -1.0, 0.0);
                self.ram.w32(FOG, 0);
                self.ram.wf32(FOG + 4, self.ram.rf32(sp) - 1.0);
                self.ram.w32(FOG + 8, 0);
                self.pop_bytes(regs, 4);
                next
            }
            0xb => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_113b98(r(self, a), b, self.ram.rf32(sp));
                self.pop_bytes(regs, 4);
                next
            }
            0xc => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let f = self.ram.rf32(b);
                let _ = self.f_1ea918(f);
                self.f_113cdc(r(self, a), f);
                next
            }
            // the object a's colour (0x20) / second colour (0x30) from b's three bytes over 255
            0xd | 0xe => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = r(self, a) + if sub == 0xd { 0x20 } else { 0x30 };
                for k in 0..3 {
                    self.ram.wf32(o + 4 * k, unit(self.ram.r8(b + k)));
                }
                next
            }
            _ => return None,
        })
    }

    // ---- op 1a: the effects (0x153f18)

    /// The effect record of model object `obj`'s slot `n` (0x70 bytes each at its 0x18).
    fn effect_slot(&mut self, obj: u32, n: u32) -> u32 {
        let k = self.f_16e40c(obj, n);
        k.wrapping_mul(0x70).wrapping_add(self.ram.r32(obj + 0x18))
    }

    /// Op 1a: the effects (0x153f18): effect objects started from the code's records, their slots' animation,
    /// trails and flags.
    pub(super) fn op_effect(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        let base = self.script_base(ctx);
        Some(match sub {
            0 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                self.f_18a8d0(r(self, a), r(self, p + 4).wrapping_add(base), r(self, p), 1);
                p + 8
            }
            1 => {
                let b2 = self.ram.r8(ip + 2) as u32;
                let (a, p) = self.operand1(ctx, regs, ip);
                self.f_18a420(r(self, a), r(self, p), r(self, p + 4).wrapping_add(base), b2);
                p + 8
            }
            2 | 4 | 0x15 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = r(self, a);
                match sub {
                    2 if o != 0 => self.f_18e504(o),
                    4 if o != 0 => self.f_18adac(o),
                    0x15 => self.f_18e568(o),
                    _ => {}
                }
                next
            }
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_18e13c(r(self, a), r(self, b));
                next
            }
            // the operand's address itself (never 0)
            5 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                if a != 0 {
                    self.f_18a784(a);
                }
                next
            }
            // slot b of the object in the game's s2 (the dispatcher's: the op table) as the result
            6 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let k = self.f_16e40c(OP_TABLE, r(self, b)) as i32;
                let t = r(self, OP_TABLE + 0x18);
                let v = if t != 0 && k >= 0 { (k as u32).wrapping_mul(0x70).wrapping_add(t) } else { 0 };
                self.set_result(regs, v);
                next
            }
            7 => {
                let b2 = self.ram.r8(ip + 2);
                let (a, p) = self.operand1(ctx, regs, ip);
                let mode = if b2 != 0 { 0x11 } else { 1 };
                self.f_18aa58(r(self, a), r(self, p + 4).wrapping_add(base), r(self, p), mode);
                p + 8
            }
            8 | 9 => {
                let b2 = self.ram.r8(ip + 2) as u32;
                let (a, p) = self.operand1(ctx, regs, ip);
                let o = r(self, a);
                let mut f = if sub == 8 {
                    (b2 & 1) << 16
                } else if b2 & 1 != 0 {
                    0x90000
                } else {
                    0x80000
                };
                if b2 & 2 != 0 {
                    f |= 0x20000;
                }
                if b2 & 4 != 0 {
                    f |= 0x40000;
                }
                if b2 & 8 != 0 {
                    f |= 0x80000;
                }
                let at = o + if sub == 8 { 0xb0 } else { 0xb4 };
                self.f_18d9d4(o, at, r(self, p).wrapping_add(base), f | 0x4000);
                p + 4
            }
            // the effects' flags word (0..2: set, or, clear) or an object's slot's flags (4, 5: word 4 or / clear;
            // 7, 8: word 0 or / clear)
            0xa => {
                let b2 = self.ram.r8(ip + 2);
                let (p, obj) = if b2 > 2 {
                    let (a, p) = self.operand1(ctx, regs, ip);
                    (p, r(self, a))
                } else {
                    (ip, 0)
                };
                let (w0, w1) = (r(self, p), r(self, p + 4));
                match b2 {
                    0 => self.f_18a5d0(w1, 0, 0, 0.0, 0.0, 0.0),
                    1 | 2 => {
                        if b2 == 1 {
                            self.f_18a5d8(w1);
                        } else {
                            self.f_18a5e8(w1);
                        }
                    }
                    4 | 5 | 7 | 8 => match b2 {
                        4 => self.f_18a5fc(obj, w0, w1),
                        5 => self.f_18a634(obj, w0, w1),
                        7 => self.f_18a670(obj, w0, w1),
                        _ => self.f_18a6a8(obj, w0, w1),
                    },
                    _ => {}
                }
                p + 8
            }
            // slot (the word after the operand)'s animation from the record after it
            0xb => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let s = self.effect_slot(r(self, a), r(self, p));
                self.ram.w32(s + 0x38, r(self, p + 4).wrapping_add(base));
                self.ram.w16(s + 0x34, 0);
                self.ram.wf32(s + 0x50, -1.0);
                self.ram.wf32(s + 0x54, 30.0);
                self.ram.wf32(s + 0x58, 1.0);
                p + 8
            }
            0xc | 0xd => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let s = self.effect_slot(r(self, a), r(self, p));
                self.ram.w32(s + if sub == 0xc { 0x54 } else { 0x58 }, r(self, b));
                p + 4
            }
            0xe => {
                let b2 = self.ram.r8(ip + 2) as u16;
                let (a, p) = self.operand1(ctx, regs, ip);
                let s = self.effect_slot(r(self, a), r(self, p));
                self.ram.w16(s + 0x34, b2);
                self.ram.w32(s + 0x50, 0);
                p + 4
            }
            0xf => {
                let b2 = self.ram.r8(ip + 2) as u32;
                let (a, p) = self.operand1(ctx, regs, ip);
                self.f_18a214(r(self, a), r(self, p), b2, self.ram.rf32(p + 4));
                p + 8
            }
            0x10 => {
                let b2 = self.ram.r8(ip + 2) as u32;
                let (a, p) = self.operand1(ctx, regs, ip);
                self.f_18a124(r(self, a), r(self, p), b2, r(self, p + 4).wrapping_add(base));
                p + 8
            }
            0x11 => {
                let b2 = self.ram.r8(ip + 2) as u32;
                let (a, p) = self.operand1(ctx, regs, ip);
                self.f_18a2a4(r(self, a), self.ram.ri16(p) as i32 as u32, b2, self.ram.ri16(p + 2) as i32 as u32);
                p + 4
            }
            0x12 => {
                let b2 = self.ram.r8(ip + 2) as u16;
                let (a, p) = self.operand1(ctx, regs, ip);
                let s = self.effect_slot(r(self, a), self.ram.ri16(p) as i32 as u32);
                self.ram.w16(s + 0x12, 0);
                self.ram.w16(s + 0x10, b2);
                self.ram.w16(s + 8, self.ram.r16(p + 2));
                self.ram.w16(s + 0xa, self.ram.r16(p + 4));
                self.ram.w16(s + 0xc, self.ram.r16(p + 6));
                self.ram.w32(s + 0x24, r(self, p + 8));
                self.ram.w32(s, r(self, s) | 0x1000_0000);
                p + 0xc
            }
            // slot's path (the record after the operand: 16-byte points ended by a negative x)
            0x13 => {
                let b2 = self.ram.r8(ip + 2) as u32;
                let (a, p) = self.operand1(ctx, regs, ip);
                let s = self.effect_slot(r(self, a), r(self, p));
                self.ram.w32(s + 0x60, r(self, p + 4).wrapping_add(base));
                self.ram.w16(s + 0x36, (b2 & 1) as u16);
                let bits = if b2 & 0x10 != 0 { 0x0108_0000 } else { 0x8_0000 };
                self.ram.w32(s + 4, r(self, s + 4) | bits);
                let path = r(self, s + 0x60);
                self.ram.copy(s + 0x40, path, 16);
                let mut n = 0u32;
                if 0.0 <= self.ram.rf32(path) {
                    n = 1;
                    while 0.0 <= self.ram.rf32(path.wrapping_add(n << 4)) {
                        n += 1;
                    }
                }
                self.ram.w16(s + 0x66, n as u16);
                for o in [0x68, 0x6a, 0x6c, 0x6e] {
                    self.ram.w16(s + o, 0);
                }
                p + 8
            }
            0x14 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let s = self.effect_slot(r(self, a), self.ram.ri16(p) as i32 as u32);
                self.ram.w32(s, r(self, s) | 0x8000);
                self.ram.w16(s + 0x12, self.ram.r16(p + 2));
                p + 4
            }
            // f12..f14: registers the game does not set
            0x16 => {
                self.f_18a6e4(0.0, 0.0, 0.0);
                ip + 4
            }
            _ => return None,
        })
    }

    // ---- op 25 (0x15c4f4)

    /// Op 25 (0x15c4f4): the fight's rounds and game state queries (0x12f9b0..0x130fc0) on a, b, their results
    /// in the result registers; 07 waits (the thread yields) while 0x130fc0 gives non-zero.
    pub(super) fn op_25(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        if sub > 9 {
            return None;
        }
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let (x, y) = (self.ram.r32(a), self.ram.r32(b));
        // the generated signatures of these lack their results: called by address
        let res = |m: &mut Self, addr: u32| m.call_prog(addr, [x, y, 0, 0, 0, 0, 0, 0], [0.0; 8]);
        // a 4-fighter fight: the rounds' decisions by its own rules (`multi`)
        if let Some(v) = self.multi_round_op(sub, x) {
            self.set_result(regs, v);
            return Some(next);
        }
        let v = match sub {
            0 => {
                self.f_12fc28(x, y);
                return Some(next);
            }
            1 if self.external_match => u32::MAX,
            1 => res(self, 0x12fd00),
            2 => res(self, 0x130e30),
            3 => res(self, 0x130bd0),
            4 => res(self, 0x130788),
            5 => res(self, 0x130944),
            6 => res(self, 0x12f9b0),
            7 => {
                let v = self.f_130fc0(x, y);
                self.set_result(regs, v);
                return Some(if v != 0 { 0 } else { next });
            }
            8 => res(self, 0x12fd80),
            _ => self.f_130b50(x),
        };
        self.set_result(regs, v);
        Some(next)
    }

    // ---- op 26 (0x15c75c)

    /// Op 26's sub-ops `battle::op_fighter` does not have (0x15c75c): the fighter `*a`'s state calls with `*b`.
    pub(super) fn op_fighter_more(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        if sub == 7 {
            let (a, next) = self.operand1(ctx, regs, ip);
            self.f_1372e0(self.ram.r32(a));
            return Some(next);
        }
        let (a, b, next) = self.operand2(ctx, regs, ip);
        let (f, x) = (self.ram.r32(a), self.ram.r32(b));
        match sub {
            0 => self.f_136c78(f, x),
            1 => {
                // a 4-fighter fight: a human's pad by its slot (`multi`)
                if self.multi_on() {
                    self.multi_pad(f);
                }
                self.f_136e58(f)
            }
            2 => self.f_136ee8(f),
            3 => self.f_136f74(f),
            // a 4-fighter fight: every pair's contact (`multi`)
            5 if self.external_match => self.guest_contact(f),
            5 if self.multi_on() => self.multi_contact(f),
            5 => self.f_137020(f),
            6 => self.f_1370f4(),
            8 => self.f_1370fc(f),
            0xc => self.f_13d150(f),
            _ => return None,
        }
        Some(next)
    }

    // ---- op 27 (0x15ca48)

    /// Op 27 (0x15ca48): the fighter's motions, forms and moves (byte 2 a signed argument, inline half-words after
    /// the operand), the vectors given as stack locals.
    pub(super) fn op_27(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        let h = |m: &Self, a: u32| m.ram.ri16(a) as i32 as u32;
        let b2 = self.ram.ri8(ip + 2) as i32 as u32;
        Some(match sub {
            0 | 0x12 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                if sub == 0 {
                    let v = self.f_131594(r(self, a));
                    self.set_result(regs, v);
                } else {
                    self.f_13196c(r(self, a), r(self, b));
                }
                next
            }
            1..=3 | 0x10 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let f = r(self, a);
                match sub {
                    1 => self.f_138960(f),
                    2 => self.f_13ea54(f),
                    3 => self.f_13ea7c(f, 0),
                    _ => self.f_147678(),
                }
                next
            }
            4 => {
                self.f_166aec(ctx, regs, ip);
                let (a, p) = self.operand1(ctx, regs, ip);
                let s = speed(self.ram.ri16(p + 2));
                self.ram.wv4(LOCALS, [0.0, 0.0, 0.0, s]);
                let n = h(self, p);
                let w = r(self, p + 4);
                self.fighter_motion_at(a, b2, n, LOCALS, w);
                p + 8
            }
            5 | 7 => {
                if sub == 5 {
                    self.f_16797c(ctx, regs, ip);
                } else {
                    self.f_1675e0(ctx, regs, ip);
                }
                let (a, p) = self.operand1(ctx, regs, ip);
                let (x, y) = (h(self, p), h(self, p + 2));
                if sub == 5 {
                    self.f_131d34(r(self, a), b2, x, y);
                } else {
                    self.f_131eb8(r(self, a), b2, x, y);
                    self.f_131f90(r(self, a));
                }
                p + 4
            }
            6 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                self.f_131e88(r(self, a), h(self, p), h(self, p + 2).wrapping_neg());
                p + 4
            }
            // the form b2 made current unless the fighter's state (its 0x12 / 16) is 3 and b2's high nibble is 0
            8 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let st = self.ram.ri16(r(self, a) + 0x12) as i32;
                if st / 16 != 3 || b2 & 0xf0 != 0 {
                    self.f_1338f0(r(self, a), b2);
                }
                next
            }
            9..=0xb | 0xd | 0xe => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let f = r(self, a);
                match sub {
                    9 => self.f_133ba0(f, b2, 1),
                    0xa => self.f_1337f0(f, b2),
                    0xb => self.f_131878(f, b2),
                    0xd => self.f_131850(f, b2),
                    _ => self.f_13185c(f, b2),
                }
                next
            }
            0xc => {
                self.f_169008(ctx, regs, ip);
                let (a, p) = self.operand1(ctx, regs, ip);
                self.f_131850(r(self, a), h(self, p));
                self.f_13185c(r(self, a), h(self, p + 2));
                p + 4
            }
            0xf => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let f = r(self, a);
                let t = r(self, ctx + 0x10);
                self.ram.w32(t + 8, r(self, t + 8) | 0x10);
                let v = r(self, r(self, r(self, f + 0x24) + 0x1c) + 0x28);
                self.ram.w32(r(self, r(self, f + 0x1c) + 0x18) + 0x5c, v);
                next
            }
            0x11 => {
                self.f_166ea0(ctx, regs, ip);
                let (a, p) = self.operand1(ctx, regs, ip);
                let n = h(self, p);
                let c = |m: &Self, o: u32| m.ram.ri16(p + o) as i32 as f32 * 0.003_906_25 * 100.0;
                let v = [c(self, 2), c(self, 4), c(self, 6), speed(self.ram.ri16(p + 8))];
                self.ram.wv4(LOCALS + 0x10, v);
                let w = r(self, p + 0xc);
                self.fighter_motion_at(a, b2, n, LOCALS + 0x10, w);
                p + 0x10
            }
            0x13 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let s = speed(self.ram.ri16(p + 2));
                self.ram.wv4(LOCALS + 0x20, [0.0, 0.0, 0.0, s]);
                let n = h(self, p);
                let t0 = h(self, p + 8);
                // (the caller also makes the weight a double in t1, which 0x13a3a0 does not read: it takes f12)
                let m = self.f_13a3a0(r(self, a), b2, n, LOCALS + 0x20, t0, self.ram.rf32(p + 0xc));
                self.f_131fa8(r(self, a), m, r(self, p + 4));
                p + 0x10
            }
            _ => return None,
        })
    }

    /// A point effect made from the vector at `v` (0x13a20c) handed to the fighter (0x131fa8), the fighter read
    /// from the operand at `a` for each call (the game re-reads it).
    fn fighter_motion_at(&mut self, a: u32, b2: u32, n: u32, v: u32, w: u32) {
        let m = self.f_13a20c(self.ram.r32(a), b2, n, v);
        self.f_131fa8(self.ram.r32(a), m, w);
    }

    // ---- op 28 (0x15d1c0)

    /// The camera-like object `o`'s vector 0x1a0 turned by the angles at `ang` (scaled by `scale`), its length at
    /// `ang + 8`, then through the object's matrix (flag `bit` of its 0x50) or moved by its 0x1e0.
    fn orbit_vector(&mut self, o: u32, ang: u32, scale: u32, bit: u32) {
        let v = o + 0x1a0;
        let k = self.ram.rf32(scale);
        let a1 = (self.ram.rf32(ang + 4) * k) as i32 as u32;
        let a2 = (self.ram.rf32(ang) * k) as i32 as u32;
        let len = self.ram.rf32(ang + 8);
        let _ = self.f_1ea918(len);
        self.f_1211fc(v, a1, a2, len);
        if self.ram.r32(o + 0x50) & bit != 0 {
            let m = [self.ram.rv4(o + 0x1b0), self.ram.rv4(o + 0x1c0), self.ram.rv4(o + 0x1d0), self.ram.rv4(o + 0x1e0)];
            let x = self.ram.rv4(v);
            let mut out = [0f32; 4];
            for (i, o) in out.iter_mut().enumerate() {
                let acc = m[0][i] * x[0];
                let acc = acc + m[1][i] * x[1];
                let acc = acc + m[2][i] * x[2];
                *o = acc + m[3][i] * x[3];
            }
            self.ram.wv4(v, out);
        } else {
            let (t, x) = (self.ram.rv4(o + 0x1e0), self.ram.rv4(v));
            self.ram.wv4(v, [t[0] + x[0], t[1] + x[1], t[2] + x[2], t[3] + x[3]]);
        }
    }

    /// Op 28 (0x15d1c0): the fight's camera objects (their angles, targets, ranges, the look-at vectors).
    pub(super) fn op_28(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        let h = |m: &Self, a: u32| m.ram.ri16(a) as i32 as u32;
        Some(match sub {
            0 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.f_140bb8(r(self, a));
                self.set_result(regs, v);
                next
            }
            1 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let _ = r(self, a);
                self.f_140c70();
                next
            }
            2..=6 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (r(self, a), r(self, b));
                match sub {
                    2 => self.f_1427f8(x, y),
                    3 => self.f_140c78(x),
                    4 => self.f_142830(x, y),
                    5 => self.f_1429bc(x, y),
                    _ => self.f_142a9c(x),
                }
                next
            }
            7 | 8 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let o = r(self, a);
                if sub == 7 {
                    self.orbit_vector(o, o + 0x140, ANGLE_SCALE_A, 8);
                } else {
                    self.orbit_vector(o, o + 0x150, ANGLE_SCALE_B, 0x80);
                }
                next
            }
            // the look-at from a's 0xb0 to its 0xc0 (0a: the other way) with the vector (b, the stack's two words)
            // (the game passes 5.0 as a double in t0; the function reads f12)
            9 | 0xa => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = r(self, a);
                let at = if sub == 9 { LOCALS } else { LOCALS + 0x10 };
                self.ram.wf32(at, r(self, b) as i32 as f32);
                self.ram.wf32(at + 4, r(self, sp) as i32 as f32);
                self.ram.w32(at + 8, r(self, sp + 4));
                self.ram.w32(at + 0xc, 0);
                if sub == 9 {
                    self.f_170dc0(CAMERA, o + 0xb0, o + 0xc0, at, 5.0);
                } else {
                    self.f_170fa0(CAMERA, o + 0xc0, o + 0xb0, at, 5.0);
                }
                self.pop_bytes(regs, 8);
                next
            }
            0xb => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let o = r(self, a);
                let x = r(self, b);
                self.ram.w32(o + 0x24, x);
                let (y, z) = (h(self, p), h(self, p + 2));
                self.ram.w32(o + 0x1c, y);
                self.ram.w32(o + 0x20, z);
                if r(self, o + 0x50) & 0x100 != 0 {
                    self.f_142c78(o + 0x1b0, x, y, z, 1);
                } else {
                    let (x, y, z) = (r(self, o + 0x24), r(self, o + 0x1c), r(self, o + 0x20));
                    self.f_142c78(o + 0x1b0, x, y, z, 0);
                }
                p + 4
            }
            0xc | 0xd | 0x11 | 0x12 => {
                if sub == 0xc || sub == 0x11 {
                    self.f_167f60(ctx, regs, ip);
                } else {
                    self.f_16839c(ctx, regs, ip);
                }
                let (a, p) = self.operand1(ctx, regs, ip);
                let o = r(self, a);
                let at = o + match sub {
                    0xc => 0x140,
                    0xd => 0x150,
                    0x11 => 0x160,
                    _ => 0x170,
                };
                for k in 0..3 {
                    self.ram.w32(at + 4 * k, r(self, p + 4 * k));
                }
                p + 0xc
            }
            0xe | 0xf => {
                if sub == 0xe {
                    self.f_1687d4(ctx, regs, ip);
                } else {
                    self.f_168bf0(ctx, regs, ip);
                }
                let (a, p) = self.operand1(ctx, regs, ip);
                let o = r(self, a) + if sub == 0xe { 0x5c } else { 0x60 };
                for k in 0..4 {
                    self.ram.w32(o + 8 * k, h(self, p + 2 * k));
                }
                p + 8
            }
            // wait (yield) while the object's flags have any of the inline word's bits
            0x10 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                if r(self, p) & r(self, r(self, a) + 0x50) != 0 {
                    0
                } else {
                    p + 4
                }
            }
            _ => return None,
        })
    }

    // ---- op 29 (0x15d8d0)

    /// Op 29 (0x15d8d0): the HUD's objects (0x145014..0x146998) on a, b (and the stack's top where popped).
    pub(super) fn op_29(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        Some(match sub {
            1 | 4 => {
                let b2 = self.ram.r8(ip + 2) as u32;
                let (a, next) = self.operand1(ctx, regs, ip);
                if sub == 1 {
                    self.f_145394(r(self, a));
                } else {
                    self.f_146304(r(self, a), b2);
                }
                next
            }
            0 | 2 | 3 | 6 | 8 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (r(self, a), r(self, b));
                match sub {
                    0 => {
                        let v = self.f_145298(x);
                        self.set_result(regs, v);
                    }
                    2 => self.f_145e50(x),
                    3 => self.f_146998(x, y),
                    6 => self.f_145498(x, y),
                    _ => self.f_146278(x, y),
                }
                next
            }
            5 | 7 | 9 => {
                let sp = self.sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y, z) = (r(self, a), r(self, b), r(self, sp));
                match sub {
                    5 => self.f_145ab0(x, y, z),
                    7 => self.f_145014(x, y, z),
                    _ => {
                        let v = self.f_146808(x, y, z);
                        self.set_result(regs, v);
                    }
                }
                self.pop_bytes(regs, 4);
                next
            }
            _ => return None,
        })
    }

    // ---- op 2b (0x15fe84)

    /// Op 2b (0x15fe84): the fight's round flow and its results (0x13f0f8..0x140b10).
    pub(super) fn op_2b(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let r = |m: &Self, a: u32| m.ram.r32(a);
        Some(match sub {
            0 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.f_13f0f8(r(self, a), r(self, b));
                next
            }
            1..=5 | 8 | 9 => {
                match sub {
                    1 => self.f_13f2ec(),
                    2 => self.f_14080c(),
                    3 => self.f_140870(),
                    4 => self.f_140880(),
                    5 => self.f_140890(),
                    8 => self.f_140ab0(),
                    _ => self.f_140abc(),
                }
                ip + 4
            }
            6 | 7 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                if sub == 6 {
                    self.f_14089c(r(self, a));
                } else {
                    self.f_1409b4(r(self, a));
                }
                next
            }
            0xa..=0xd => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let x = r(self, a);
                let v = match sub {
                    0xa => self.f_140af4(x),
                    // the generated signatures of 0x140b10 and 0x14027c lack their argument / result
                    0xb => self.call_prog(0x140b10, [x, 0, 0, 0, 0, 0, 0, 0], [0.0; 8]),
                    0xc => self.call_prog(0x14027c, [x, 0, 0, 0, 0, 0, 0, 0], [0.0; 8]),
                    _ => self.f_13f588(x),
                };
                self.set_result(regs, v);
                next
            }
            _ => return None,
        })
    }
}
