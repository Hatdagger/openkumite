//! The script ops the port had none of (engine addition): ops 09, 0b, 0c, 0d, 13, 15, 17, 1b, 1c, 1d, 1e, 21 and
//! 2a as the program's handlers run them (the handlers by the VM's op table at 0x1f64a0; their operands decoded as
//! the program's 0x14a218 / 0x14a3a4 do, `vm::operand1` / `operand2`), calling the program's code (`prog`).
//!
//! Each handler is the game's C function ported from its machine code: a switch on the sub-op byte, the operands'
//! addresses, the inline words after them, the thread's stack (popped where the game pops it), the calls with the
//! registers the game sets. A sub-op the game's jump table sends to its default (the instruction pointer given back
//! unchanged, which would hang the thread) is `None`.
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return, clippy::too_many_arguments)]

use super::ram::Ram;
use super::vm::{T_RESULT, T_SP};
use super::Machine;

impl Machine {
    /// Ops 09, 0b, 0c, 0d, 13, 15, 17, 1b, 1c, 1d, 1e, 21, 2a: the handler of `op`'s sub-op `sub`.
    pub(super) fn op_more(&mut self, ctx: u32, regs: u32, ip: u32, op: u8, sub: u8) -> Option<u32> {
        match op {
            0x09 => self.op_09(ctx, regs, ip, sub),
            0x0b => self.op_0b(ctx, regs, ip, sub),
            0x0c => self.op_0c(ctx, regs, ip, sub),
            0x0d => self.op_0d(ctx, regs, ip, sub),
            0x13 => self.op_13(ctx, regs, ip, sub),
            0x15 => self.op_15(ctx, regs, ip, sub),
            // Op 17 (0x1530e0): the handler gives the instruction pointer back unchanged for every sub-op.
            0x17 => None,
            0x1b => self.op_1b(ctx, regs, ip, sub),
            0x1c => self.op_1c(ctx, regs, ip, sub),
            0x1d => self.op_1d(ctx, regs, ip, sub),
            0x1e => self.op_1e(ctx, regs, ip, sub),
            0x21 => self.op_21(ctx, regs, ip, sub),
            0x2a => self.op_2a(ctx, regs, ip, sub),
            _ => None,
        }
    }
}

// ---- ops 09, 0b, 0c, 0d, 13, 15, 1b

/// The word holding the stack pointer of the stack buffers (as `prog`'s files keep them: 0 not used yet, the stack
/// starts at `STACK_TOP`).
const STACK_PTR: u32 = 0x01ff_fff0;
/// The top of the stack buffers (the program's stack is the last MiB of RAM).
const STACK_TOP: u32 = 0x01ff_f000;
/// The memory pool the script ops allocate from (op 0d).
const POOL: u32 = 0x001f_4e78;
/// The file name prefix ("host0:", 7 bytes with its NUL) of the script's log file (op 15).
const HOST_PREFIX: u32 = 0x0020_cdd0;
/// The address op 1b.f1 marks (a code size measure, the program's small data).
const PC_MARK: u32 = 0x0020_df7c;

/// A stack frame of `n` bytes (16-byte aligned) on the stack buffers: its address.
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

/// VU0's VFTOI0: a float to an integer, truncated toward zero, saturated.
fn ftoi0(f: f32) -> u32 {
    f as i32 as u32
}

/// The program's unsigned integer to float conversion (a negative word halved with its low bit kept, converted,
/// doubled).
fn u2f(v: u32) -> f32 {
    if (v as i32) < 0 {
        let h = (v & 1) | (v >> 1);
        let f = h as i32 as f32;
        f + f
    } else {
        v as i32 as f32
    }
}

impl Machine {
    /// The thread's stack pointer.
    fn more_sp(&self, regs: u32) -> u32 {
        self.ram.r32(regs + T_SP)
    }

    /// sprintf into `buf` of the format at `fmt` whose conversions are all `%4.2f` (op 0b's matrix rows) with the
    /// doubles `args` (the C library's 0x1ebd30 with its double conversion).
    fn sprintf_f(&mut self, buf: u32, fmt: u32, args: [f64; 4]) {
        let f = self.ram.cstr(fmt);
        let mut out = String::new();
        let mut k = 0;
        let mut rest = f.as_str();
        while let Some(i) = rest.find('%') {
            out.push_str(&rest[..i]);
            let r = &rest[i..];
            if let Some(t) = r.strip_prefix("%4.2f") {
                out.push_str(&format!("{:4.2}", args.get(k).copied().unwrap_or(0.0)));
                k += 1;
                rest = t;
            } else if let Some(t) = r.strip_prefix("%%") {
                out.push('%');
                rest = t;
            } else {
                out.push('%');
                rest = &r[1..];
            }
        }
        out.push_str(rest);
        let bytes = out.into_bytes();
        self.ram.write(buf, &bytes);
        self.ram.w8(buf + bytes.len() as u32, 0);
    }

    /// Op 09: integer vectors (0x14d314): print, to floats, copy, add / subtract the popped vector, push, pop.
    fn op_09(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // the vector printed "(%d,%d,%d,%d)" to the script's log
            0 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let buf = frame_enter(&mut self.ram, 0x100);
                let args = [self.ram.r32(a), self.ram.r32(a + 4), self.ram.r32(a + 8), self.ram.r32(a + 0xc), 0, 0];
                self.f_1ebd30(buf, 0x001f_f730, args);
                self.f_14a080(ctx, buf);
                frame_leave(&mut self.ram, buf, 0x100);
                next
            }
            // a = b's integers as floats (VITOF0)
            1 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = [0, 4, 8, 0xc].map(|o| self.ram.ri32(b + o) as f32);
                self.ram.wv4(a, v);
                next
            }
            // a = b (16 bytes)
            2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.ram.copy(a, b, 16);
                next
            }
            // a = b + / - the vector the stack's top points at, popped
            3 | 4 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let sp = self.more_sp(regs);
                for o in [0, 4, 8, 0xc] {
                    let p = self.ram.r32(sp);
                    let (x, y) = (self.ram.r32(b + o), self.ram.r32(p + o));
                    self.ram.w32(a + o, if sub == 3 { x.wrapping_add(y) } else { x.wrapping_sub(y) });
                }
                self.drop_top(regs);
                next
            }
            // push x, y, z, w
            5 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                for o in [0, 4, 8, 0xc] {
                    let w = self.ram.r32(a + o);
                    let sp = self.more_sp(regs).wrapping_sub(4);
                    self.ram.w32(regs + T_SP, sp);
                    self.ram.w32(sp, w);
                }
                next
            }
            // pop w, z, y, x
            6 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                for o in [0xc, 8, 4, 0] {
                    let sp = self.more_sp(regs);
                    let w = self.ram.r32(sp);
                    self.ram.w32(regs + T_SP, sp.wrapping_add(4));
                    self.ram.w32(a + o, w);
                }
                next
            }
            _ => return None,
        })
    }

    /// Op 0b: 4x4 float matrices (0x14e154): print, copy, multiply by the popped matrix, transpose, the inverse of a
    /// rigid transform, translate by the popped vector, identity, push, pop.
    fn op_0b(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // the matrix printed "[%4.2f,%4.2f,%4.2f,%4.2f]" three times: the x, y, z of its four rows
            0 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let buf = frame_enter(&mut self.ram, 0x100);
                for c in [0, 4, 8] {
                    let mut d = [0.0f64; 4];
                    for (k, r) in [0, 0x10, 0x20, 0x30].into_iter().enumerate() {
                        let x = self.ram.rf32(a + r + c);
                        d[k] = f64::from_bits(self.f_1ea918(x));
                    }
                    self.sprintf_f(buf, 0x001f_f760, d);
                    self.f_14a080(ctx, buf);
                }
                frame_leave(&mut self.ram, buf, 0x100);
                next
            }
            // a = b (64 bytes)
            1 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let m: Vec<u8> = self.ram.slice(b, 0x40).to_vec();
                self.ram.write(a, &m);
                next
            }
            // a's row k = the popped matrix's row k times b (row vector times matrix), the stack popped
            2 => {
                let s0 = self.more_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let p = self.ram.r32(s0);
                let m = [self.ram.rv4(b), self.ram.rv4(b + 0x10), self.ram.rv4(b + 0x20), self.ram.rv4(b + 0x30)];
                for k in 0..4u32 {
                    let v = self.ram.rv4(p + 0x10 * k);
                    let mut r = [0.0f32; 4];
                    for (i, ri) in r.iter_mut().enumerate() {
                        *ri = m[0][i] * v[0] + m[1][i] * v[1] + m[2][i] * v[2] + m[3][i] * v[3];
                    }
                    self.ram.wv4(a + 0x10 * k, r);
                }
                self.drop_top(regs);
                next
            }
            // a = b transposed (the MMI word shuffles)
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let mut w = [[0u32; 4]; 4];
                for (r, row) in w.iter_mut().enumerate() {
                    for (c, x) in row.iter_mut().enumerate() {
                        *x = self.ram.r32(b + 0x10 * r as u32 + 4 * c as u32);
                    }
                }
                for c in 0..4 {
                    for r in 0..4 {
                        self.ram.w32(a + 0x10 * c as u32 + 4 * r as u32, w[r][c]);
                    }
                }
                next
            }
            // a = the inverse of the rigid transform b: its 3x3 part transposed (the 4th column 0), its translation
            // -T * R^t, b's row 3 w kept
            4 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let rows = [self.ram.rv4(b), self.ram.rv4(b + 0x10), self.ram.rv4(b + 0x20)];
                let t = self.ram.rv4(b + 0x30);
                let tr: [[f32; 4]; 3] = [0, 1, 2].map(|c| [rows[0][c], rows[1][c], rows[2][c], 0.0]);
                let mut v = [0.0f32; 4];
                for i in 0..3 {
                    v[i] = tr[0][i] * t[0] + tr[1][i] * t[1] + tr[2][i] * t[2];
                }
                // VSUB.xyz vf4, vf4, vf4: row 3 minus itself (0, NaN for an infinity), then minus the product
                #[allow(clippy::eq_op)]
                let z = [(t[0] - t[0]) - v[0], (t[1] - t[1]) - v[1], (t[2] - t[2]) - v[2], t[3]];
                for (k, r) in tr.iter().enumerate() {
                    self.ram.wv4(a + 0x10 * k as u32, *r);
                }
                self.ram.wv4(a + 0x30, z);
                next
            }
            // a = b translated by the popped vector (row 3's x y z), the stack popped; then on as 6 with the next
            // instruction (the program's case falls through)
            5 => {
                let s0 = self.more_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let p = self.ram.r32(s0);
                let v = self.ram.rv4(p);
                let mut t = self.ram.rv4(b + 0x30);
                let rows: Vec<u8> = self.ram.slice(b, 0x30).to_vec();
                t = [t[0] + v[0], t[1] + v[1], t[2] + v[2], t[3]];
                self.ram.write(a, &rows);
                self.ram.wv4(a + 0x30, t);
                self.drop_top(regs);
                self.mat_identity(ctx, regs, next)
            }
            6 => self.mat_identity(ctx, regs, ip),
            // push the 16 floats in order
            7 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                for k in 0..16 {
                    let w = self.ram.r32(a + 4 * k);
                    let sp = self.more_sp(regs).wrapping_sub(4);
                    self.ram.w32(regs + T_SP, sp);
                    self.ram.w32(sp, w);
                }
                next
            }
            // pop 16 values into a from its last element, each through the program's float to unsigned to float
            8 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                for r in (0..4u32).rev() {
                    for c in (0..4u32).rev() {
                        let sp = self.more_sp(regs);
                        let v = self.f_1ea818(self.ram.rf32(sp));
                        self.ram.w32(regs + T_SP, sp.wrapping_add(4));
                        self.ram.wf32(a + r * 0x10 + c * 4, u2f(v));
                    }
                }
                next
            }
            _ => return None,
        })
    }

    /// Op 0b.06 (also the tail of 0b.05): the operand at `ip` set to the identity matrix.
    fn mat_identity(&mut self, ctx: u32, regs: u32, ip: u32) -> u32 {
        let (a, next) = self.operand1(ctx, regs, ip);
        self.ram.wv4(a + 0x30, [0.0, 0.0, 0.0, 1.0]);
        self.ram.wv4(a + 0x20, [0.0, 0.0, 1.0, 0.0]);
        self.ram.wv4(a + 0x10, [0.0, 1.0, 0.0, 0.0]);
        self.ram.wv4(a, [1.0, 0.0, 0.0, 0.0]);
        next
    }

    /// The RGBA word of the four floats `v` clamped to 0..255 (VMAX / VMINI, VFTOI0).
    fn rgba_word(v: [f32; 4]) -> u32 {
        // VMAX then VMINI (not clamp: a NaN stays a NaN as the VU's compare gives it)
        #[allow(clippy::manual_clamp)]
        let c = v.map(|x| ftoi0(x.max(0.0).min(255.0)));
        c[1] << 8 | c[0] | c[2] << 16 | c[3] << 24
    }

    /// Op 0c: RGBA colours (bytes in a word) (0x14e6a8): print, to floats, from floats, copy, add / subtract /
    /// scale by the popped value, compare.
    fn op_0c(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // printed "(R%d,G%d,B%d,A%d) "
            0 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let buf = frame_enter(&mut self.ram, 0x100);
                let w = self.ram.r32(a);
                let args = [w & 0xff, self.ram.r8(a + 1) as u32, self.ram.r8(a + 2) as u32, w >> 24, 0, 0];
                self.f_1ebd30(buf, 0x001f_f780, args);
                self.f_14a080(ctx, buf);
                frame_leave(&mut self.ram, buf, 0x100);
                next
            }
            // a = b's four bytes as floats
            1 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                for k in 0..4 {
                    let f = u2f(self.ram.r8(b + k) as u32);
                    self.ram.wf32(a + 4 * k, f);
                }
                next
            }
            // a = the floats b as bytes (truncated, not clamped)
            2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let c = self.ram.rv4(b).map(ftoi0);
                self.ram.w32(a, c[1] << 8 | c[0] | c[2] << 16 | c[3] << 24);
                next
            }
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.ram.w32(a, self.ram.r32(b));
                next
            }
            // a = b + / - the popped integer (each channel), or b * the popped float, clamped; the stack popped
            4..=6 => {
                let s3 = self.more_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let mut v = [0.0f32; 4];
                for (k, x) in v.iter_mut().enumerate() {
                    *x = u2f(self.ram.r8(b + k as u32) as u32);
                }
                if sub == 6 {
                    let s = self.ram.rf32(s3);
                    v = v.map(|x| x * s);
                } else {
                    for x in v.iter_mut() {
                        let n = self.ram.ri32(s3) as f32;
                        *x = if sub == 4 { n + *x } else { *x - n };
                    }
                }
                self.ram.w32(a, Self::rgba_word(v));
                self.drop_top(regs);
                next
            }
            // the result = a - b (as words)
            7 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                self.ram.w32(regs + T_RESULT, self.ram.r32(a).wrapping_sub(self.ram.r32(b)));
                next
            }
            _ => return None,
        })
    }

    /// Op 0d: memory (0x14f3c0): blocks of the pool at 0x1f4e78 allocated / resized / freed, copied, filled,
    /// saved to a file, the pool's map printed.
    fn op_0d(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // r19 and the result = a new block of *a bytes (0 from the bottom, 1 from the top), or of the largest
            // free size (2)
            0..=2 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = match sub {
                    0 => self.f_123544(POOL, self.ram.r32(a)),
                    1 => self.f_1236a4(POOL, self.ram.r32(a)),
                    _ => {
                        let n = self.f_12381c(POOL);
                        self.f_123544(POOL, n)
                    }
                };
                self.set_result(regs, v);
                next
            }
            // the block *a resized to *b bytes
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.f_123788(POOL, self.ram.r32(a), self.ram.r32(b));
                self.set_result(regs, v);
                next
            }
            4 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let p = self.ram.r32(a);
                if p != 0 {
                    self.f_123424(POOL, p);
                }
                next
            }
            // memcpy(*a, *b, the stack's top) / memset(*a, *b, the stack's top), the stack popped
            5 | 6 => {
                let s0 = self.more_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y, n) = (self.ram.r32(a), self.ram.r32(b), self.ram.r32(s0));
                if sub == 5 {
                    self.f_1eb914(x, y, n);
                } else {
                    self.f_1ebac8(x, y, n);
                }
                self.drop_top(regs);
                next
            }
            // the block saved to a file (0x123d40 with *a and the inline string's address; its third argument is
            // a leftover register of the operand decoder in the program, 0 here), the string skipped
            7 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = self.f_123d40(self.ram.r32(a), next, 0);
                self.set_result(regs, v);
                self.after_string(next)
            }
            // (a null block: the program's v0 left over, the operand a's address)
            8 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let blk = self.ram.r32(b);
                let v = self.f_123d40(self.ram.r32(a), blk, 0);
                self.set_result(regs, if blk == 0 { a } else { v });
                next
            }
            9 => {
                self.f_123860(POOL);
                ip + 4
            }
            _ => return None,
        })
    }

    /// Op 13: the pause controller (0x151e4c): selected (0x11cfe4), ended (0x11d07c), stepped with a pad (0x11d0b4,
    /// its state the result), a delay set (0x11cf54).
    fn op_13(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            0 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.f_11cfe4(self.ram.r32(a));
                next
            }
            1 => {
                self.f_11d07c();
                ip + 4
            }
            2 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = self.f_11d0b4(self.ram.r32(a));
                self.set_result(regs, v);
                next
            }
            3 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.f_11cf54(self.ram.r32(a));
                next
            }
            _ => return None,
        })
    }

    /// Op 15: the script's log file (0x1521a8): 0 opened ("host0:" and the inline name; its handle + 1 in the VM
    /// block's 0x30), 1 closed.
    fn op_15(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let _ = regs;
        let v = self.ram.r32(ctx + 0x10);
        match sub {
            0 => {
                let name = ip + 4;
                let buf = frame_enter(&mut self.ram, 0x100);
                self.ram.copy(buf, HOST_PREFIX, 4);
                self.ram.w16(buf + 4, self.ram.r16(HOST_PREFIX + 4));
                self.ram.w8(buf + 6, self.ram.r8(HOST_PREFIX + 6));
                self.f_1ebfc4(buf, name);
                let fd = self.f_1d55c0(buf, 0x602, 0, 0, 0, 0, 0, 0);
                frame_leave(&mut self.ram, buf, 0x100);
                self.ram.w32(v + 0x30, fd);
                if self.ram.ri32(v + 0x30) < 0 {
                    self.f_11fac8();
                } else {
                    self.ram.w32(v + 0x30, self.ram.r32(v + 0x30).wrapping_add(1));
                }
                Some(self.after_string(name))
            }
            1 => {
                let fd = self.ram.ri32(v + 0x30);
                if fd > 0 {
                    self.f_1d5780((fd - 1) as u32);
                }
                self.ram.w32(self.ram.r32(ctx + 0x10) + 0x30, 0);
                Some(ip + 4)
            }
            _ => None,
        }
    }

    /// Op 1b: the fighters' conditions and debug marks (0x1547d4), on the script's fighter (its VM block's 0x38)
    /// and that fighter's opponent (its 0x24). Every sub-op the program does not know is skipped (ip + 4).
    fn op_1b(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let s3 = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x38);
        let a0 = self.ram.r32(s3 + 0x24);
        Some(match sub {
            0x00 => ip + 0xc,
            // a trail between two joints (0x154bdc) from the inline record after the operand
            0x01 => {
                let s0 = self.ram.r8(ip + 2) as u32;
                let (a, p) = self.operand1(ctx, regs, ip);
                let (j1, j2, end) = (self.ram.r16(p) as u32, self.ram.r16(p + 2) as u32, self.ram.r16(p + 6) as u32);
                let (start, k) = (self.ram.r8(p + 4) as u32, self.ram.r8(p + 5) as u32);
                let w = self.ram.r32(a);
                self.f_154bdc(s3, j1, j2, end, start, k, w, s0);
                p + 8
            }
            // the opponent's 0x14e += the inline halfword
            0x40 => {
                let v = self.ram.r16(a0 + 0x14e).wrapping_add(self.ram.r16(ip + 2));
                self.ram.w16(a0 + 0x14e, v);
                ip + 4
            }
            // *a = the direction of the vector b in degrees (0x17b240); the result = it truncated
            0x80 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let f = self.f_17b240(b);
                self.ram.wf32(a, f);
                self.ram.w32(regs + T_RESULT, self.ram.rf32(a) as i32 as u32);
                next
            }
            // the result = 1 when the fighter's (byte 3 0) or the opponent's form record has flag 4
            0x81 => {
                let f = if self.ram.r8(ip + 3) == 0 { s3 } else { a0 };
                let on = self.ram.r32(self.ram.r32(f + 0x114)) & 4 != 0;
                self.ram.w32(regs + T_RESULT, on as u32);
                ip + 4
            }
            // the result = 1 when the fighter's (byte 3 0) or the opponent's angle 0x1a0 in degrees is over 90
            // either way (the C library's doubles)
            0xc0 => {
                let f = if self.ram.r8(ip + 3) != 0 { a0 } else { s3 };
                let x = self.ram.ri32(f + 0x1a0) as f32 * 0.005_493_164;
                let mut d = self.f_1ea918(x);
                if (self.f_1e9a78(d, 0) as i32) < 0 {
                    d = self.f_1e94e8(0, d);
                }
                let k = self.ram.r64(0x0020_0238);
                let r = if (self.f_1e9a78(d, k) as i32) > 0 { 1 } else { 0 };
                self.ram.w32(regs + T_RESULT, r);
                ip + 4
            }
            // the result = 1 / -1 / 0 as the fighter's (byte 2 0) or the opponent's height (0x15c minus its model's
            // root joint's y) is above *a by more than 0x20c0b0, below by more than 0x20c0b4, or neither
            0xc1 => {
                let f = if self.ram.r8(ip + 2) == 0 { s3 } else { a0 };
                let s0 = self.ram.r32(f + 0x110);
                let f20 = self.ram.rf32(f + 0x15c);
                let (a, next) = self.operand1(ctx, regs, ip);
                let j = self.ram.ri16(self.ram.r32(self.ram.r32(self.ram.r32(s0 + 0x10) + 0x1c) + 0x28) + 6) as i32;
                let m = (j << 6) as u32;
                let y = self.ram.rf32(m.wrapping_add(self.ram.r32(s0 + 0x1c)) + 0x34);
                let f2 = -y + f20;
                let r = if self.ram.rf32(0x0020_c0b0) < f2 - self.ram.rf32(a) {
                    1
                } else if self.ram.rf32(0x0020_c0b4) < self.ram.rf32(a) - f2 {
                    -1i32 as u32
                } else {
                    0
                };
                self.ram.w32(regs + T_RESULT, r);
                next
            }
            // the fighter's (byte 2 0) or the opponent's 0x244 lowered toward 0x248 by (byte 3, or one from 0x264)
            // percent of 0x254
            0xe0 => {
                let w = self.ram.r32(ip);
                let mut a1 = (w as i32) >> 24;
                let f = if (w >> 16) & 0xff == 0 { s3 } else { a0 };
                if self.ram.ri32(f + 0x248) < self.ram.ri32(f + 0x244) {
                    if a1 == 0 {
                        let n = (self.ram.ri32(f + 0x264).wrapping_mul(4).wrapping_add(0x3bff)).wrapping_mul(100);
                        a1 = n / 0x257f6;
                    }
                    let d = a1.wrapping_mul(self.ram.ri32(f + 0x254)) / 100;
                    let v = self.ram.ri32(f + 0x244).wrapping_sub(d);
                    self.ram.wi32(f + 0x244, v);
                    let lo = self.ram.ri32(f + 0x248);
                    if v < lo {
                        self.ram.wi32(f + 0x244, lo);
                    }
                }
                ip + 4
            }
            0xf0 => {
                self.f_1ebbd8(0x0020_cdd8);
                ip + 4
            }
            0xf1 => {
                let p = ip + 4;
                self.ram.w32(PC_MARK, p);
                self.f_1ebbd8(0x0020_0188);
                p
            }
            0xf2 => {
                self.f_1ebbd8(0x0020_0198);
                self.ram.w32(PC_MARK, 0);
                ip + 4
            }
            _ => ip + 4,
        })
    }
}

// ---- ops 1c, 1e, 21

impl Machine {
    /// The thread's stack pointer (ops 1c, 1e, 21).
    fn w2_sp(&self, regs: u32) -> u32 {
        self.ram.r32(regs + super::vm::T_SP)
    }

    /// The thread's stack popped by `n` bytes (ops 1c, 1e, 21).
    fn w2_pop(&mut self, regs: u32, n: u32) {
        let sp = self.w2_sp(regs);
        self.ram.w32(regs + super::vm::T_SP, sp.wrapping_add(n));
    }

    /// Both result registers (r19 and the last result) set to `v`.
    fn w2_result(&mut self, regs: u32, v: u32) {
        self.ram.w32(regs + super::vm::T_R19, v);
        self.ram.w32(regs + super::vm::T_RESULT, v);
    }

    /// Op 1c: model object matrices and vectors (0x155288): a 3D triangle, the object's +0x50 / +0x60 / +0x70 / +0x90
    /// vectors set, added to, read, matrices turned about x / y / z, the debug text position, a shuffle, a look
    /// matrix, angles, directions, task list moves.
    fn op_1c(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // a triangle through the matrix a of the points b and the stack's [2] / [1], colour the stack's [0]
            // (0x18f510 with the 2D drawing's flags, 0x1f4de8), 3 words popped
            0 => {
                let s0 = self.w2_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let flags = (self.ram.r32(0x001f_4dec) as u64) << 32 | self.ram.r32(0x001f_4de8) as u64;
                let (a3, t0, t1) = (self.ram.r32(s0 + 8), self.ram.r32(s0 + 4), self.ram.r32(s0));
                self.f_18f510(flags, a, b, a3, t0, t1);
                self.w2_pop(regs, 0xc);
                next
            }
            // the object *a's +0x70 = b (16 bytes), a word popped
            1 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                self.ram.copy(o.wrapping_add(0x70), b, 16);
                self.w2_pop(regs, 4);
                next
            }
            // b = the object *a's +0x90
            2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(a);
                self.ram.copy(b, o.wrapping_add(0x90), 16);
                next
            }
            // the object *a's +0x60 / +0x50 / +0x70 = b
            3 | 5 | 7 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let off = match sub {
                    3 => 0x60,
                    5 => 0x50,
                    _ => 0x70,
                };
                let o = self.ram.r32(a);
                self.ram.copy(o.wrapping_add(off), b, 16);
                next
            }
            // the object *a's +0x60 / +0x50 / +0x70 += b (VADD.xyzw)
            4 | 6 | 8 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let off = match sub {
                    4 => 0x60,
                    6 => 0x50,
                    _ => 0x70,
                };
                let p = self.ram.r32(a).wrapping_add(off);
                let (x, y) = (self.ram.rv4(p), self.ram.rv4(b));
                self.ram.wv4(p, std::array::from_fn(|k| x[k] + y[k]));
                next
            }
            // the matrix a = the matrix b turned about x (9), y (10), z (11) by the float on the stack, popped
            9..=0xb => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let f = self.ram.rf32(self.w2_sp(regs));
                match sub {
                    9 => self.f_1d77a8(a, b, f),
                    0xa => self.f_1d7850(a, b, f),
                    _ => self.f_1d7700(a, b, f),
                }
                self.w2_pop(regs, 4);
                next
            }
            // the debug text's position (0x1f4c0a.. halfwords: y + the screen's 0x1f41b8, y, x) and the debug
            // print of the string at 0x20cde0
            0xc => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let y = self.ram.r16(a);
                self.ram.w16(0x001f_4c0c, y);
                let v = self.ram.r16(0x001f_41b8).wrapping_add(self.ram.r16(a));
                self.ram.w16(0x001f_4c0a, v);
                let x = self.ram.r16(b);
                self.ram.w16(0x001f_4c0e, x);
                self.f_10feb0(0x0020_cde0);
                next
            }
            // the *b words at *a shuffled: each swapped with the one at (rand * 13) % *b
            0xd => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let mut s0: u32 = 0;
                if self.ram.r32(b) != 0 {
                    loop {
                        let r = self.f_1ebc38().wrapping_mul(0xd);
                        let n = self.ram.r32(b);
                        let mut j = if n == 0 { 0 } else { r % n };
                        if (j as i32) < 0 {
                            j = j.wrapping_neg();
                        }
                        let base = self.ram.r32(a);
                        let pi = s0.wrapping_mul(4).wrapping_add(base);
                        let w = self.ram.r32(pi);
                        let pj = j.wrapping_mul(4).wrapping_add(base);
                        self.ram.w32(pi, self.ram.r32(pj));
                        let base = self.ram.r32(a);
                        self.ram.w32(j.wrapping_mul(4).wrapping_add(base), w);
                        s0 = s0.wrapping_add(1);
                        if s0 >= self.ram.r32(b) {
                            break;
                        }
                    }
                }
                next
            }
            // a = the matrix looking along b: rows r = up x n, n = b normalized, s = r x n, (0, 0, 0, 1); up = x
            // when |n.y| exceeds the double at 0x2002e8, else y
            0xe => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let v = self.ram.rv4(b);
                let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).abs().sqrt();
                let q = if len == 0.0 { f32::MAX } else { 1.0 / len };
                let n = [v[0] * q, v[1] * q, v[2] * q, 0.0];
                let mut d = self.f_1ea918(n[1]);
                if (self.f_1e9a78(d, 0) as i32) < 0 {
                    d = self.f_1e94e8(0, d);
                }
                let c = self.ram.r64(0x0020_02e8);
                let up = if (self.f_1e9a78(d, c) as i32) <= 0 { [0.0, 1.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0, 1.0] };
                // VOPMULA / VOPMSUB: fs x ft
                let cross = |p: [f32; 4], q: [f32; 4]| [p[1] * q[2] - q[1] * p[2], p[2] * q[0] - q[2] * p[0], p[0] * q[1] - q[0] * p[1], 0.0];
                let r = cross(up, n);
                let s = cross(r, n);
                self.ram.wv4(a, r);
                self.ram.wv4(a + 0x10, n);
                self.ram.wv4(a + 0x20, s);
                self.ram.wv4(a + 0x30, [0.0, 0.0, 0.0, 1.0]);
                next
            }
            // a = the angle b (0x10000 a turn) in degrees; the last result its integer part
            0xf => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let f = self.ram.ri32(b) as f32 * f32::from_bits(0x3bb4_0000);
                self.ram.wf32(a, f);
                let f = self.ram.rf32(a);
                self.ram.wi32(regs + super::vm::T_RESULT, f as i32);
                next
            }
            // a = the direction of the fighter *b's facing (its +0x24 object's +0x1d4) and elevation (+0x284)
            0x10 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let f = self.ram.r32(b);
                let y = self.ram.r32(self.ram.r32(f.wrapping_add(0x24)).wrapping_add(0x1d4)).wrapping_add(0x4000);
                let e = self.ram.r32(f.wrapping_add(0x284)).wrapping_add(0x4000);
                self.f_121170(a, y.wrapping_neg(), e.wrapping_neg(), 0.0);
                next
            }
            // a = the direction of the angle *b's +0x194 (level)
            0x11 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let f = self.ram.r32(b);
                let y = self.ram.r32(f.wrapping_add(0x194)).wrapping_add(0x4000);
                self.f_121170(a, y.wrapping_neg(), 0, 0.0);
                next
            }
            // the task *a moved after (0x12, 0x14: also flagged 0x100) or before (0x13) the task *b
            0x12..=0x14 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (self.ram.r32(a), self.ram.r32(b));
                if sub == 0x13 {
                    self.f_124fd4(x, y);
                } else {
                    self.f_124fa4(x, y);
                }
                if sub == 0x14 {
                    let t = self.ram.r32(a);
                    self.ram.w32(t, self.ram.r32(t) | 0x100);
                }
                next
            }
            _ => return None,
        })
    }

    /// Op 1e: vectors (0x158600): an object's vectors read / set / added / subtracted by the popped vector, a
    /// chase, an approach, a point on an ellipse, a reversed copy, random vectors, the objects' code pointer and
    /// buffers, a thread's state, angles to degrees, remainder, absolute value, fractional part.
    fn op_1e(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // r19 = the record of the list at *0x1f6cec whose +0x10 is *a (0 none)
            0 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = self.f_1585b0(self.ram.r32(a));
                self.w2_result(regs, v);
                next
            }
            // by the mode *a: 0 the object *b's +0x50 / +0x60 / +0x70 / +0x90 = the vector the stack's top points
            // at, 1 that vector = it, 2 += it, 3 -= it (sub-op 4: the sum / difference goes to +0x50); popped
            1..=4 => {
                let s0 = self.w2_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let o = self.ram.r32(b);
                let mode = self.ram.r32(a);
                let off = [0x50, 0x60, 0x70, 0x90][sub as usize - 1];
                let p = o.wrapping_add(off);
                let dst = if sub == 4 { o.wrapping_add(0x50) } else { p };
                match mode {
                    0 => {
                        let v = self.ram.r32(s0);
                        self.ram.copy(p, v, 16);
                    }
                    1 => {
                        let v = self.ram.r32(s0);
                        self.ram.copy(v, p, 16);
                    }
                    2 | 3 => {
                        let v = self.ram.r32(s0);
                        let (x, y) = (self.ram.rv4(p), self.ram.rv4(v));
                        let r: [f32; 4] = std::array::from_fn(|k| if mode == 2 { x[k] + y[k] } else { x[k] - y[k] });
                        self.ram.wv4(dst, r);
                    }
                    _ => {}
                }
                self.w2_pop(regs, 4);
                next
            }
            // a chase: per axis, the speed b += or -= the step (the stack's [0]) toward the target (the stack's
            // [1]), a += b; 2 words popped
            0xa => {
                let s0 = self.w2_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (t, st) = (self.ram.r32(s0 + 4), self.ram.r32(s0));
                for o in [0, 4, 8] {
                    let x = self.ram.rf32(a + o);
                    let v = if x < self.ram.rf32(t + o) { self.ram.rf32(b + o) + self.ram.rf32(st + o) } else { self.ram.rf32(b + o) - self.ram.rf32(st + o) };
                    self.ram.wf32(b + o, v);
                    let x = self.ram.rf32(a + o);
                    self.ram.wf32(a + o, v + x);
                }
                self.w2_pop(regs, 8);
                next
            }
            // an approach: a += (the target the stack's top points at - a) / *b (unsigned), per axis; popped
            0xb => {
                let s0 = self.w2_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let t = self.ram.r32(s0);
                for o in [0, 4, 8] {
                    let d = self.ram.rf32(t + o) - self.ram.rf32(a + o);
                    let n = self.ram.r32(b);
                    let n = if (n as i32) < 0 {
                        let h = ((n & 1) | (n >> 1)) as i32 as f32;
                        h + h
                    } else {
                        n as i32 as f32
                    };
                    let f = d / n;
                    let x = self.ram.rf32(a + o);
                    self.ram.wf32(a + o, f + x);
                }
                self.w2_pop(regs, 4);
                next
            }
            // a = the centre (the stack's [1]) + the radii (the stack's [0]) x (sin b.x, -cos b.y, cos b.z) by the
            // sine table (0x20c4d4); 2 words popped
            0xc => {
                let s0 = self.w2_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (c, r) = (self.ram.r32(s0 + 4), self.ram.r32(s0));
                let table = self.ram.r32(0x0020_c4d4);
                let i = self.ram.r32(b).wrapping_add(2) & 0xfffc;
                let x = self.ram.rf32(i.wrapping_add(table)) * self.ram.rf32(r) + self.ram.rf32(c);
                self.ram.wf32(a, x);
                let cos = |m: &Self, v: u32| {
                    let i = (((v.wrapping_add(2) as i32) >> 2) as u32).wrapping_add(0x1000) & 0x3fff;
                    m.ram.rf32((i << 2).wrapping_add(table))
                };
                let y = self.ram.rf32(c + 4) - cos(self, self.ram.r32(b + 4)) * self.ram.rf32(r + 4);
                self.ram.wf32(a + 4, y);
                let z = cos(self, self.ram.r32(b + 8)) * self.ram.rf32(r + 8) + self.ram.rf32(c + 8);
                self.ram.wf32(a + 8, z);
                self.w2_pop(regs, 8);
                next
            }
            // an operand decoded, nothing else
            0xd => self.operand1(ctx, regs, ip).1,
            // a = the stack's four words reversed (a.x = the 4th word up ...); 4 words popped
            0x14 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let s = self.w2_sp(regs);
                for (k, o) in [0xc, 8, 4, 0].into_iter().enumerate() {
                    let w = self.ram.r32(s + o);
                    self.ram.w32(a + 4 * k as u32, w);
                }
                self.w2_pop(regs, 0x10);
                next
            }
            // a = four random integers in [*b, the stack's top word) ((hi - lo) * (rand & 0x7fff) >> 15 + lo);
            // popped
            0x15 => {
                let s1 = self.w2_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                for o in [0, 4, 8, 0xc] {
                    let r = self.f_1ebc38();
                    let lo = self.ram.r32(b);
                    let d = self.ram.r32(s1).wrapping_sub(lo);
                    let v = (d.wrapping_mul(r & 0x7fff) >> 15).wrapping_add(lo);
                    self.ram.w32(a + o, v);
                }
                self.w2_pop(regs, 4);
                next
            }
            // the object *a's +0x18 record's +0xb8 = the inline code offset as an address
            0x16 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
                let v = self.ram.r32(next).wrapping_add(base);
                let o = self.ram.r32(self.ram.r32(a).wrapping_add(0x18));
                self.ram.w32(o.wrapping_add(0xb8), v);
                next + 4
            }
            // the object *a cleared: +0 and the byte +0x4c 0, its buffers +0x1c, +0x20, +0x24, +0x40, +0x2c given
            // back to the pool 0x1f4e78
            0x17 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let s0 = self.ram.r32(a);
                self.ram.w32(s0, 0);
                self.ram.w8(s0.wrapping_add(0x4c), 0);
                for off in [0x1c, 0x20, 0x24, 0x40, 0x2c] {
                    let p = self.ram.r32(s0.wrapping_add(off));
                    if p != 0 {
                        self.f_123424(0x001f_4e78, p);
                    }
                    self.ram.w32(s0.wrapping_add(off), 0);
                }
                next
            }
            // the record 0x1585f8 finds for *a cleared (+0, the byte +0x14, its buffer +0x10 given back)
            0x18 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let s0 = self.f_1585f8(self.ram.r32(a));
                if s0 == 0 {
                    return Some(next);
                }
                self.ram.w32(s0, 0);
                self.ram.w8(s0.wrapping_add(0x14), 0);
                let p = self.ram.r32(s0.wrapping_add(0x10));
                if p != 0 {
                    self.f_123424(0x001f_4e78, p);
                }
                self.ram.w32(s0.wrapping_add(0x10), 0);
                next
            }
            // both results = 1 when thread (the inline i16 at ip + 2) runs (its ip non-zero)
            0x19 => {
                let n = self.ram.ri16(ip + 2) as i32;
                let t = (n.wrapping_mul(0x60) as u32).wrapping_add(self.ram.r32(ctx + 0x10));
                let v = (self.ram.r32(t.wrapping_add(0x58)) != 0) as u32;
                self.w2_result(regs, v);
                ip + 4
            }
            // both results = the angle *a in degrees, truncated
            0x1a => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let f = self.f_120e1c(self.ram.r32(a));
                self.w2_result(regs, f as i32 as u32);
                next
            }
            // *a %= *b (unsigned; 0 for a zero divisor)
            0x1b => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (x, y) = (self.ram.r32(a), self.ram.r32(b));
                self.ram.w32(a, if y == 0 { 0 } else { x % y });
                next
            }
            // *a = |*a| (integer)
            0x1c => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let v = self.ram.ri32(a);
                self.ram.wi32(a, if v < 0 { v.wrapping_neg() } else { v });
                next
            }
            // *a = the fractional part of *a / *b (floats; the integer part by __fixunssfsi)
            0x1d => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let f = self.ram.rf32(a) / self.ram.rf32(b);
                self.ram.wf32(a, f);
                let i = self.f_1ea818(self.ram.rf32(a));
                let f = self.ram.rf32(a) - i as i32 as f32;
                self.ram.wf32(a, f);
                next
            }
            _ => return None,
        })
    }

    /// Op 21: two-part effects (0x15a2a4): one made (a task 0x146ae8 and its two records from the code's tables),
    /// a part's target / time set, a flag, a fighter's state queried.
    fn op_21(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // a task (priority the stack's top + 0x1d, update 0x146ae8, 0x50 bytes) with its two records (0x70
            // bytes from the pool 0x1f4e78) filled from the two inline code tables; both results = it; popped
            0 => {
                let pri = self.ram.r32(self.w2_sp(regs)).wrapping_add(0x1d);
                let s3 = self.f_1248ac(pri, 0x0014_6ae8, 0x50);
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
                let s1 = self.ram.r32(p).wrapping_add(base);
                let s2 = self.ram.r32(p + 4).wrapping_add(base);
                let next = p + 8;
                self.ram.w32(s3, 0);
                self.ram.w32(s3.wrapping_add(4), self.ram.r32(s1));
                let k = self.ram.r32(a).wrapping_mul(4);
                self.ram.w32(s3.wrapping_add(0xc), self.ram.r32(k.wrapping_add(0x001f_54f8)));
                let r = self.f_123544(0x001f_4e78, 0x70);
                self.ram.w32(s3.wrapping_add(0x10), r);
                let r = self.f_123544(0x001f_4e78, 0x70);
                self.ram.w32(s3.wrapping_add(0x14), r);
                for (slot, src) in [(0x10u32, s1), (0x14, s2)] {
                    let rec = |m: &Self| m.ram.r32(s3.wrapping_add(slot));
                    let w = self.ram.r32(src.wrapping_add(4));
                    self.ram.w32(rec(self), w);
                    let w = self.ram.r32(b);
                    self.ram.w32(rec(self).wrapping_add(4), w);
                    // the model of the first record's +4 for both
                    let m = self.ram.r32(self.ram.r32(s3.wrapping_add(0x10)).wrapping_add(4));
                    let v = self.ram.r32(src.wrapping_add(8)).wrapping_mul(0x24).wrapping_add(self.ram.r32(m.wrapping_add(0x2c)));
                    self.ram.w32(rec(self).wrapping_add(8), v);
                    for (d, s) in [(0xc, 8), (0x10, 0xc), (0x14, 0x10), (0x18, 0x14), (0x1c, 0x18), (0x20, 0x20), (0x24, 0x24), (0x28, 0x28)] {
                        let w = self.ram.r32(src.wrapping_add(s));
                        self.ram.w32(rec(self).wrapping_add(d), w);
                    }
                    self.ram.wf32(rec(self).wrapping_add(0x50), 1.0);
                    self.ram.wf32(rec(self).wrapping_add(0x54), 1.0);
                    let w = self.ram.r32(src.wrapping_add(0x1c));
                    self.ram.w32(rec(self).wrapping_add(0x58), w);
                }
                let r2 = self.ram.r32(s3.wrapping_add(0x14));
                for (d, s) in [(0x20, 0x10), (0x24, 0x14), (0x28, 0x18), (0x2c, 0x1c)] {
                    let w = self.ram.r32(r2.wrapping_add(s));
                    self.ram.w32(s3.wrapping_add(d), w);
                }
                self.w2_result(regs, s3);
                self.w2_pop(regs, 4);
                next
            }
            // the part (the stack's [2]: 0 the first record, 1 the second) of the effect *a: with a time (the
            // stack's [1]) its target = the vector the stack's [0] points at, the mode *b + 4 (flag 8: the steps
            // per frame computed, the counter = the time; flag 0x10: the counter = 4 x the time); with none, its
            // position set at once (the second part's also on the two extra records when the effect's flag 1);
            // 3 words popped
            1 => {
                let s0 = self.w2_sp(regs);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let s3 = self.ram.r32(a);
                let part = self.ram.r32(s0 + 8);
                if part == 0 || part == 1 {
                    let slot = if part == 0 { 0x10 } else { 0x14 };
                    if self.ram.r32(s0 + 4) != 0 {
                        let rec = self.ram.r32(s3.wrapping_add(slot));
                        self.ram.w32(rec, self.ram.r32(rec) & 0xffff_ffe7);
                        let rec = self.ram.r32(s3.wrapping_add(slot));
                        let v = self.ram.r32(b).wrapping_add(4) | self.ram.r32(rec);
                        self.ram.w32(rec, v);
                        let rec = self.ram.r32(s3.wrapping_add(slot));
                        self.ram.w32(rec.wrapping_add(0x60), self.ram.r32(s0 + 4));
                        let a0 = self.ram.r32(s3.wrapping_add(slot));
                        let src = self.ram.r32(s0);
                        self.ram.copy(a0.wrapping_add(0x30), src, 16);
                        if self.ram.r32(b) & 8 != 0 {
                            let mut r = a0;
                            for k in [0u32, 4, 8] {
                                let f = (self.ram.rf32(r + 0x30 + k) - self.ram.rf32(r + 0x20 + k)) / self.ram.ri32(r + 0x60) as f32;
                                self.ram.wf32(r + 0x40 + k, f);
                                r = self.ram.r32(s3.wrapping_add(slot));
                            }
                            let v1 = self.ram.r32(s3.wrapping_add(slot));
                            self.ram.w32(v1.wrapping_add(0x5c), self.ram.r32(v1.wrapping_add(0x60)));
                        } else if self.ram.r32(b) & 0x10 != 0 {
                            let v1 = self.ram.r32(s3.wrapping_add(slot));
                            self.ram.w32(v1.wrapping_add(0x5c), self.ram.r32(v1.wrapping_add(0x60)) << 2);
                        }
                    } else {
                        let rec = self.ram.r32(s3.wrapping_add(slot));
                        let src = self.ram.r32(s0);
                        self.ram.copy(rec.wrapping_add(0x20), src, 16);
                        self.ram.w32(rec, self.ram.r32(rec) & 0xffff_ffe3);
                        if part == 1 && self.ram.r32(s3.wrapping_add(4)) & 1 != 0 {
                            let v1 = self.ram.r32(s3.wrapping_add(0x18));
                            let src = self.ram.r32(s0);
                            self.ram.copy(v1.wrapping_add(0x20), src, 16);
                            let r4 = self.ram.r32(s3.wrapping_add(0x1c));
                            self.ram.copy(r4.wrapping_add(0x20), src, 16);
                            self.ram.w32(v1, self.ram.r32(v1) & 0xffff_ffe3);
                            let r4 = self.ram.r32(s3.wrapping_add(0x1c));
                            self.ram.w32(r4, self.ram.r32(r4) & 0xffff_ffe3);
                        }
                    }
                }
                self.w2_pop(regs, 0xc);
                next
            }
            // the effect *a's flag 0x10 (+4) set when *b, else cleared
            2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let s3 = self.ram.r32(a);
                let v = self.ram.r32(s3.wrapping_add(4));
                let v = if self.ram.r32(b) == 0 { v & 0xffff_ffef } else { v | 0x10 };
                self.ram.w32(s3.wrapping_add(4), v);
                next
            }
            // the fighter *a queried by *b: 0 its gauge (+0x264: 0 below 0x1e00, 3 at 0x3bff, else 2), 1 its
            // +0x12 / 16; both results set (another query: nothing)
            3 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let f = self.ram.r32(a);
                let q = self.ram.r32(b);
                let v = if q == 0 {
                    let g = self.ram.ri32(f.wrapping_add(0x264));
                    if g < 0x1e00 {
                        0
                    } else if g == 0x3bff {
                        3
                    } else {
                        2
                    }
                } else if q == 1 {
                    let h = self.ram.ri16(f.wrapping_add(0x12)) as i32;
                    (if h < 0 { h + 0xf } else { h }) >> 4
                } else {
                    return Some(next);
                };
                self.w2_result(regs, v as u32);
                next
            }
            _ => return None,
        })
    }
}

// ---- op 1d

/// Op 1d's effect request block (the hit / effect parameters the fighters' tasks read on message 0x800): +0 / +0x10
/// two vectors, +0x1ac the player (+1), +0x1b0 the request, +0x1b8.. its words, +0x1d0 the fighter.
const FX_REQ: u32 = 0x001f_4070;
/// Op 1d's effect slots: 5 rows of 8 task pointers (0x20 bytes a row).
const FX_SLOTS: u32 = 0x001f_7550;
/// A short the effect requests scale by (0 none, 0x80 the full amount).
const FX_SCALE: u32 = 0x001f_4bea;
/// The current fighter record (its +0xc the player, i16).
const FX_FIGHTER: u32 = 0x001f_4240;
/// The game's memory pool.
const FX_POOL: u32 = 0x001f_4e78;
/// The effect tasks' update (op 1d.00 .. 1d.04, 1d.0d, 1d.1a) and the trail tasks' (1d.1c .. 1d.1f).
const FX_TASK: u32 = 0x0019_0aa8;
const FX_TRAIL_TASK: u32 = 0x001a_5ca0;
/// Doubles of the program's constants: 1/128, 0.0703125, 8 and 128.
const FX_D_128TH: u64 = 0x3f80_0000_0000_0000;
const FX_D_0703: u64 = 0x3fb2_0000_0000_0000;
const FX_D_8: u64 = 0x4020_0000_0000_0000;
const FX_D_128: u64 = 0x4060_0000_0000_0000;

impl Machine {
    /// The thread's stack pointer (op 1d).
    fn fx_sp(&self, regs: u32) -> u32 {
        self.ram.r32(regs + super::vm::T_SP)
    }

    /// The thread's stack popped by `n` bytes (op 1d).
    fn fx_pop(&mut self, regs: u32, n: u32) {
        let sp = self.fx_sp(regs);
        self.ram.w32(regs + super::vm::T_SP, sp.wrapping_add(n));
    }

    /// A stack buffer of `n` bytes for a handler's locals passed by address (the stack buffers `prog` keeps at the
    /// word 0x1fffff0, top 0x1fff000).
    fn fx_frame(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    fn fx_unframe(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// The program's unsigned word to float (a negative word halved with its low bit kept, converted, doubled).
    fn fx_u2f(v: u32) -> f32 {
        if (v as i32) < 0 {
            let f = ((v & 1) | (v >> 1)) as i32 as f32;
            f + f
        } else {
            v as i32 as f32
        }
    }

    /// An inline angle word (0x800 a half turn) as degrees: v * 180 / 2048 - 360.
    fn fx_angle(v: u32) -> f32 {
        Self::fx_u2f(v) * 180.0 * 0.000_488_281_25 - 360.0
    }

    /// A count of 0 made 1, above 0x200 made 0x200.
    fn fx_count(v: u32) -> u32 {
        if v == 0 {
            1
        } else if v < 0x201 {
            v
        } else {
            0x200
        }
    }

    /// The matrix at `m` times the vector `v` (VMULAx / VMADDAy / VMADDAz / VMADDw).
    fn fx_mat_vec(&self, m: u32, v: [f32; 4]) -> [f32; 4] {
        let r: [[f32; 4]; 4] = std::array::from_fn(|i| self.ram.rv4(m + 0x10 * i as u32));
        std::array::from_fn(|k| r[0][k] * v[0] + r[1][k] * v[1] + r[2][k] * v[2] + r[3][k] * v[3])
    }

    /// The angles vector `v` made a direction (0x121b64, in place on a stack buffer), turned by the fighter `f`'s
    /// object's first matrix: the result.
    fn fx_turned(&mut self, f: u32, v: [f32; 4]) -> [f32; 4] {
        let l = self.fx_frame(0x10);
        self.ram.wv4(l, v);
        self.f_121b64(l, l);
        let d = self.ram.rv4(l);
        self.fx_unframe(l, 0x10);
        let m = self.ram.r32(self.ram.r32(f + 0x110) + 0x1c);
        self.fx_mat_vec(m, d)
    }

    /// The fighter's (word 0x284, 0x27c as integer angles) facing as a direction turned by its object's matrix into
    /// the request's second vector (op 1d.0b, 0c, 13).
    fn fx_facing(&mut self, f: u32) {
        let k = 0.005_493_164_f32;
        let x = self.ram.ri32(f + 0x284) as f32 * k;
        let y = self.ram.ri32(f + 0x27c) as f32 * k;
        let v = self.fx_turned(f, [x, y, 0.0, 0.0]);
        self.ram.wv4(FX_REQ + 0x10, v);
    }

    /// The bone `bone`'s matrix of the fighter `f` (0x1584a0 with its record and object).
    fn fx_bone(&mut self, f: u32, bone: u32) -> u32 {
        let (r, o) = (self.ram.r32(f + 0x114), self.ram.r32(f + 0x110));
        self.f_1584a0(r, o, bone)
    }

    /// Up to `n` model objects of the model set `set` (0x17290c(set, -1), each marked 0x100), until none is left;
    /// `src` is the operand re-read for each when given. In a 4-fighter fight all `n` or none.
    fn fx_collect(&mut self, src: Option<u32>, set: u32, n: u32) -> Vec<u32> {
        let mut v = Vec::new();
        while (v.len() as i32) < n as i32 {
            let s = match src {
                Some(a) => self.ram.r32(a),
                None => set,
            };
            let o = self.f_17290c(s, (-1i32) as u32);
            if o == 0 {
                break;
            }
            v.push(o);
            self.ram.w32(o, self.ram.r32(o) | 0x100);
        }
        // a 4-fighter fight (engine): the common sets hold the copies two fighters' effects use; an effect that
        // finds fewer free than it asks for is not made (its script may address each copy it asked for)
        if (v.len() as u32) < n && self.multi_on() {
            for &o in &v {
                self.ram.w32(o, self.ram.r32(o) & !0x100);
            }
            v.clear();
        }
        v
    }

    /// An effect task's head: kind, the fighter record of the moment, its code (the inline word `code` + the
    /// script's base), its empty list at +0xe8.
    fn fx_head(&mut self, ctx: u32, t: u32, kind: u32, code: u32) {
        self.ram.w32(t, kind);
        self.ram.w32(t + 4, 0);
        let f = self.ram.r32(FX_FIGHTER);
        self.ram.w32(t + 0xa4, f);
        self.ram.w32(t + 0xa0, 0);
        let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
        self.ram.w32(t + 0xd0, code.wrapping_add(base));
        self.ram.w32(t + 0xe8, 1);
        self.ram.w32(t + 0xec, t + 0xe8);
        self.ram.w32(t + 0xf0, t + 0xe8);
    }

    /// The model's bone counts: (its parts, s6: the skin's or else the parts' count; k: s6 + its +0x24).
    fn fx_parts(&self, model: u32) -> (u32, u32) {
        let d = self.ram.r32(model + 0x1c);
        let mut s6 = self.ram.r32(d + 0x1c);
        if s6 == 0 {
            s6 = self.ram.r32(d + 0xc);
        }
        (s6, s6.wrapping_add(self.ram.r32(d + 0x24)))
    }

    /// The effect task `t`'s model copies (t+0xdc of them, records of 0x18 bytes at t+0xe0) made from the objects
    /// `objs`, their objects (0xc0 bytes, `s6` parts of 0xb0, `k` matrices of 0x40, `s6` vectors of 0x10 twice) laid
    /// out from `s2`, each linked and reset, its packets pointed at its matrices (0x105054).
    fn fx_models(&mut self, t: u32, objs: &[u32], s6: u32, k: u32, mut s2: u32) {
        let mut i: u32 = 0;
        while (i as i32) < self.ram.ri32(t + 0xdc) {
            let s1 = s2;
            let rec = i.wrapping_mul(0x18);
            let e0 = self.ram.r32(t + 0xe0);
            self.ram.w32(rec.wrapping_add(e0), 0);
            let o = objs.get(i as usize).copied().unwrap_or(0);
            self.ram.w32(rec.wrapping_add(self.ram.r32(t + 0xe0)) + 4, o);
            self.ram.w32(rec.wrapping_add(self.ram.r32(t + 0xe0)) + 8, s2);
            self.f_16e510(s2);
            self.f_16e6fc(s2);
            self.ram.w32(s2, 0);
            let r = rec.wrapping_add(self.ram.r32(t + 0xe0));
            self.ram.w32(s2 + 0x10, self.ram.r32(r + 4));
            let parts = s2 + 0xc0;
            self.ram.w32(s2 + 0x14, parts);
            self.ram.w32(s2 + 0x1c, s6.wrapping_mul(0xb0).wrapping_add(parts));
            self.ram.w32(s2 + 0x18, 0);
            self.ram.w32(s2 + 0xb0, 0);
            self.ram.w32(s2 + 0xb4, 0);
            self.f_1786b0(parts, s6);
            let r = rec.wrapping_add(self.ram.r32(t + 0xe0));
            self.ram.w32(r + 0x10, (k << 6).wrapping_add(self.ram.r32(s2 + 0x1c)));
            let r = rec.wrapping_add(self.ram.r32(t + 0xe0));
            self.ram.w32(r + 0x14, (s6 << 4).wrapping_add(self.ram.r32(r + 0x10)));
            let r = rec.wrapping_add(self.ram.r32(t + 0xe0));
            s2 = (s6 << 4).wrapping_add(self.ram.r32(r + 0x14));
            let (obj, mats) = (self.ram.r32(r + 4), self.ram.r32(s1 + 0x1c));
            self.f_105054(obj, mats);
            i += 1;
        }
    }

    /// Op 1d.00 / 1d.02 / 1d.04: an effect task (kind 1 or 3, priority `prio`) of the model copies `objs` of
    /// `model`, `size` bytes of work each, `extra` 0x80 bytes more each (kind 3's, at t+0xe4, cleared).
    fn fx_copies(&mut self, ctx: u32, code: u32, prio: u32, kind: u32, set: u32, model: u32, objs: &[u32], size: u32, extra: bool) -> u32 {
        let t = self.f_1248ac(prio, FX_TASK, 0x100);
        if t == 0 {
            return 0;
        }
        self.f_1ebac8(t, 0, 0x100);
        self.fx_head(ctx, t, kind, code);
        self.ram.w32(t + 0xd8, set);
        self.ram.w32(t + 0xdc, objs.len() as u32);
        let (s6, k) = self.fx_parts(model);
        let n = self.ram.r32(t + 0xdc);
        let al = |v: u32| v.wrapping_add(0xf) & 0xffff_fff0;
        let mut bytes = al(n.wrapping_mul(0x18));
        if extra {
            bytes = bytes.wrapping_add(al(n << 7));
        }
        bytes = bytes.wrapping_add(al(size.wrapping_mul(n)));
        let each = s6.wrapping_mul(0xb0).wrapping_add((k << 6) + 0xc0).wrapping_add(s6 << 5);
        let e0 = self.f_123544(FX_POOL, bytes.wrapping_add(each.wrapping_mul(n)));
        self.ram.w32(t + 0xe0, e0);
        let n = self.ram.r32(t + 0xdc);
        let mut p = al(n.wrapping_mul(0x18)).wrapping_add(e0);
        if extra {
            self.ram.w32(t + 0xe4, p);
            let e4 = p;
            p = al(n << 7).wrapping_add(p);
            self.ram.w32(t + 0xbc, p);
            let s2 = al(size.wrapping_mul(n)).wrapping_add(p);
            self.f_1ebac8(e4, 0, n << 7);
            self.fx_models(t, objs, s6, k, s2);
        } else {
            self.ram.w32(t + 0xbc, p);
            let s2 = al(size.wrapping_mul(n)).wrapping_add(p);
            self.fx_models(t, objs, s6, k, s2);
        }
        t
    }

    /// The effect request block's player word from the operand `a` (its descriptor byte `d`): the word itself for an
    /// immediate (0x3f), else the fighter's player + 1 (op 1d.13 .. 1d.16).
    fn fx_player(&mut self, ip: u32, a: u32) {
        let v = if self.ram.r8(ip + 2) == 0x3f { self.ram.r32(a) } else { (self.ram.ri16(self.ram.r32(a) + 0xc) as i32 + 1) as u32 };
        self.ram.w32(0x001f_421c, v);
    }

    /// A request scaled by the effect scale (op 1d.06 / 1d.07): the frames word `v` into +0x1c0 / +0x1c4.
    fn fx_scaled(&mut self, v: u32) {
        let bea = self.ram.ri16(FX_SCALE) as i32;
        if bea >= 0x80 {
            self.ram.w32(FX_REQ + 0x1c0, v);
            self.ram.w32(FX_REQ + 0x1c4, 1);
        } else {
            let f20 = bea as f32;
            let s0 = self.f_1ea918(Self::fx_u2f(v));
            let d = self.f_1ea918(f20);
            let d = self.f_1e9550(d, FX_D_128TH);
            let d = self.f_1e9550(s0, d);
            let r = self.f_1e9b80(d);
            self.ram.w32(FX_REQ + 0x1c0, r.wrapping_add(1));
            let d = self.f_1ea918(f20);
            let d = self.f_1e97f8(FX_D_128, d);
            let r = self.f_1e9b80(d);
            self.ram.w32(FX_REQ + 0x1c4, r);
        }
    }

    /// Op 1d: the effects (0x1559c8): effect tasks of model copies, trails, and the effect requests the fighters'
    /// tasks take with message 0x800 (the request block at 0x1f4070), the effect slots at 0x1f7550.
    fn op_1d(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        const G: u32 = FX_REQ;
        Some(match sub {
            // an effect task of copies of the model set *a (count *b, work size popped)
            0 | 2 | 4 => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let s2 = self.fx_sp(regs);
                let (n, src, set0) = match sub {
                    0 => (Self::fx_count(self.ram.r32(b)), Some(a), 0),
                    2 => (Self::fx_count(self.ram.r32(s2 + 4)), None, self.ram.r32(a)),
                    _ => (Self::fx_count(self.ram.r32(b)), Some(a), 0),
                };
                let set_b = if sub == 2 { self.ram.r32(b) } else { 0 };
                let objs = self.fx_collect(src, set0, n);
                let pop = if sub == 0 { 4 } else { 8 };
                if objs.is_empty() {
                    if sub != 2 {
                        self.f_1ebbd8(0x0020_0268);
                    }
                    self.set_result(regs, 0);
                    self.fx_pop(regs, pop);
                    return Some(q + 4);
                }
                let (prio, size) = if sub == 4 { (self.ram.r32(s2), self.ram.r32(s2 + 4)) } else { (0x19, self.ram.r32(s2)) };
                let code = self.ram.r32(q);
                let t = if sub == 2 {
                    let model = set0;
                    self.fx_copies(ctx, code, prio, 3, set_b, model, &objs, size, true)
                } else {
                    let set = self.ram.r32(a);
                    self.fx_copies(ctx, code, prio, 1, set, set, &objs, size, false)
                };
                if t == 0 {
                    return Some(q + 4);
                }
                self.set_result(regs, t);
                self.fx_pop(regs, pop);
                q + 4
            }
            // an effect task of kind 2 (count *b, work size popped): its 0x80-byte records cleared
            1 => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let s0 = self.fx_sp(regs);
                let t = self.f_1248ac(0x19, FX_TASK, 0x100);
                if t == 0 {
                    self.set_result(regs, 0);
                    self.fx_pop(regs, 4);
                    return Some(q + 4);
                }
                self.f_1ebac8(t, 0, 0x100);
                self.ram.w32(t, 2);
                self.ram.w32(t + 4, 0);
                self.ram.w32(t + 0xd8, self.ram.r32(a));
                let f = self.ram.r32(FX_FIGHTER);
                self.ram.w32(t + 0xa4, f);
                self.ram.w32(t + 0xa0, 0);
                self.ram.w32(t + 0xdc, Self::fx_count(self.ram.r32(b)));
                let code = self.ram.r32(q);
                self.fx_head(ctx, t, 2, code);
                let n = self.ram.r32(t + 0xdc);
                let al = |v: u32| v.wrapping_add(0xf) & 0xffff_fff0;
                let e4 = self.f_123544(FX_POOL, (n << 7).wrapping_add(al(self.ram.r32(s0).wrapping_mul(n))));
                self.ram.w32(t + 0xe4, e4);
                let n = self.ram.r32(t + 0xdc);
                self.ram.w32(t + 0xbc, al(n << 7).wrapping_add(e4));
                self.f_1ebac8(e4, 0, n << 7);
                self.set_result(regs, t);
                self.fx_pop(regs, 4);
                q + 4
            }
            // an effect task of kind 4 with the inline code word
            3 => {
                let t = self.f_1248ac(0x19, FX_TASK, 0x100);
                if t == 0 {
                    self.set_result(regs, 0);
                } else {
                    self.f_1ebac8(t, 0, 0x100);
                    let code = self.ram.r32(ip + 4);
                    self.fx_head(ctx, t, 4, code);
                    self.set_result(regs, t);
                }
                ip + 8
            }
            // request 6: at the fighter *a's bone, turned by the inline angles
            5 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let s0 = self.ram.r32(a);
                if self.ram.ri16(FX_SCALE) == 0 {
                    return Some(p + 0x10);
                }
                let m = self.fx_bone(s0, self.ram.r32(p));
                self.ram.copy(G, m + 0x30, 16);
                let v = [Self::fx_angle(self.ram.r32(p + 8)), Self::fx_angle(self.ram.r32(p + 0xc)), 0.0, 1.0];
                let d = self.fx_turned(s0, v);
                self.ram.wv4(G + 0x10, d);
                self.ram.w32(G + 0x1d0, s0);
                self.ram.w32(G + 0x1b8, self.ram.r32(p + 4));
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, 6);
                self.f_124d98(0x800, 1);
                p + 0x10
            }
            // request 7, scaled
            6 | 7 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let s2 = self.ram.r32(a);
                let len = if sub == 6 { 0x10 } else { 0x14 };
                if self.ram.ri16(FX_SCALE) == 0 {
                    return Some(p + len);
                }
                self.fx_scaled(self.ram.r32(p + 4));
                self.ram.w32(G + 0x1d0, s2);
                let (x, y) = if sub == 6 { (8, 0xc) } else { (0xc, 0x10) };
                self.ram.wf32(G + 0x1d8, Self::fx_angle(self.ram.r32(p + x)));
                self.ram.wf32(G + 0x1dc, Self::fx_angle(self.ram.r32(p + y)));
                self.ram.w32(G + 0x1b8, self.ram.r32(p));
                let w = if sub == 6 { 1 } else { self.ram.r32(p + 8) };
                self.ram.w32(G + 0x1bc, w);
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, 7);
                self.f_124d98(0x800, 1);
                p + len
            }
            // the frames *a scaled by the effect scale (as a result)
            8 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let bea = self.ram.ri16(FX_SCALE) as i32;
                let s0 = self.f_1ea918(Self::fx_u2f(self.ram.r32(a)));
                let d = self.f_1ea918(bea as f32);
                let f = if bea >= 0x80 {
                    let d = self.f_1e9550(d, FX_D_0703);
                    let d = self.f_1e94e8(d, FX_D_8);
                    let d = self.f_1e9550(s0, d);
                    self.f_1e9d20(d)
                } else {
                    let d = self.f_1e9550(d, FX_D_128TH);
                    let d = self.f_1e9550(s0, d);
                    self.f_1e9d20(d)
                };
                let v = self.f_1ea818(f);
                self.set_result(regs, v);
                p
            }
            // requests 0xa then 0x13 at the fighter *a's bone
            9 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let s1 = self.ram.r32(a);
                let m = self.fx_bone(s1, self.ram.r32(p));
                let s2 = m + 0x30;
                self.ram.copy(G, s2, 16);
                self.ram.w32(G + 0x1d0, s1);
                self.ram.w32(G + 0x1c4, self.ram.r32(p + 4));
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, 0xa);
                self.f_124d98(0x800, 1);
                self.ram.copy(G, s2, 16);
                self.ram.wv4(G + 0x10, [0.0; 4]);
                self.ram.w32(G + 0x1d0, s1);
                self.ram.w32(G + 0x1b8, self.ram.r32(p + 4));
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, 0x13);
                self.f_124d98(0x800, 1);
                p + 8
            }
            // request 0x17 at the fighter *a's bone
            0xa => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let v = self.ram.r32(a);
                self.ram.w32(G + 0x1d0, v);
                let m = self.fx_bone(v, self.ram.r32(p));
                self.ram.w32(G + 0x1c8, m);
                self.ram.w32(G + 0x1c4, self.ram.r32(p + 4));
                self.ram.w32(G + 0x1b8, self.ram.r32(p + 8));
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, 0x17);
                self.f_124d98(0x800, 1);
                p + 0xc
            }
            // the inline request for the player of *a, at the fighter *b's bone, along its facing
            0xb | 0xc => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let s2 = self.ram.r32(a);
                let s1 = self.ram.r32(b);
                self.fx_facing(s1);
                let m = self.fx_bone(s1, self.ram.r32(p + 4));
                self.ram.w32(G + 0x1c8, m);
                self.ram.w32(G + 0x1d0, s1);
                self.ram.w32(G + 0x1b8, self.ram.r32(p + 8));
                if sub == 0xc {
                    self.ram.w32(G + 0x1bc, self.ram.r32(p + 0xc));
                }
                self.ram.w32(G + 0x1ac, (self.ram.ri16(s2 + 0xc) as i32 + 1) as u32);
                self.ram.w32(G + 0x1b0, self.ram.r32(p));
                self.f_124d98(0x800, 1);
                p + if sub == 0xb { 0xc } else { 0x10 }
            }
            // an effect slot's task (kind 6) for the id *b in the player's row (the inline word, or the current
            // fighter's player + 1 when negative): the one there already (result -1), else a new one in the row's
            // first free slot (none when the row is full)
            0xd => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let s1 = if (self.ram.ri32(q + 4)) < 0 { (self.ram.ri16(self.ram.r32(FX_FIGHTER) + 0xc) as i32 + 1) as u32 } else { self.ram.r32(q + 4) };
                let (mut used, mut free, mut found) = (0u32, 0u32, false);
                for k in 0..8u32 {
                    let v = self.ram.r32((k << 2).wrapping_add(s1 << 5).wrapping_add(FX_SLOTS));
                    if v != 0 {
                        used += 1;
                        if self.ram.r32(v + 8) == self.ram.r32(b) {
                            self.ram.w32(regs + super::vm::T_RESULT, (-1i32) as u32);
                            self.ram.w32(regs + super::vm::T_R19, v);
                            return Some(q + 8);
                        }
                    } else if !found {
                        free = k;
                        found = true;
                    }
                }
                if used == 8 {
                    self.set_result(regs, 0);
                    return Some(q + 8);
                }
                let s0 = self.f_124830(self.ram.r32(a), FX_TASK, 0x100);
                if s0 == 0 {
                    self.set_result(regs, 0);
                    return Some(q + 8);
                }
                self.f_1ebac8(s0, 0, 0x100);
                self.ram.w32(s0, 6);
                self.ram.w32(s0 + 4, 0);
                self.ram.w32(s0 + 0xa4, 0);
                self.ram.w32(s0 + 0xa0, 0);
                let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
                self.ram.w32(s0 + 0xd0, self.ram.r32(q).wrapping_add(base));
                self.ram.w32(s0 + 0xe8, 1);
                self.ram.w32(s0 + 0xec, s0 + 0xe8);
                self.ram.w32(s0 + 0xf0, s0 + 0xe8);
                self.ram.w32((free << 2).wrapping_add(s1 << 5).wrapping_add(FX_SLOTS), s0);
                self.ram.w32(s0 + 8, self.ram.r32(b));
                self.ram.w32(s0 + 0x58, s1);
                self.ram.w32(s0 + 0x5c, free);
                self.set_result(regs, s0);
                q + 8
            }
            // the effect slots cleared
            0xe => {
                for row in 0..5u32 {
                    for k in 0..8u32 {
                        self.ram.w32((k << 2) + (row << 5) + FX_SLOTS, 0);
                    }
                }
                ip + 4
            }
            // message 0x800 to every task (or to the tasks until *b took it) for the player of the popped fighter
            0xf => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let v = self.ram.r32(self.fx_sp(regs));
                let pl = if (v as i32) < 0 { 0 } else { (self.ram.ri16(v + 0xc) as i32 + 1) as u32 };
                self.ram.w32(0x001f_421c, pl);
                self.ram.w32(0x001f_4220, self.ram.r32(a));
                if self.ram.ri32(b) < 0 {
                    self.f_124d2c(0x800);
                } else {
                    let n = self.ram.r32(b);
                    self.f_124d98(0x800, n);
                }
                self.fx_pop(regs, 4);
                q
            }
            // requests 2 / 3: the inline data (its length by the kind *b) for the fighter *a, the popped word
            0x10 | 0x11 => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let sp = self.fx_sp(regs);
                self.ram.w32(G + 0x1d0, self.ram.r32(a));
                self.ram.w32(G + 0x1cc, q);
                let k = self.ram.r32(b);
                self.ram.w32(G + 0x1b8, k);
                self.ram.w32(G + 0x1bc, self.ram.r32(sp));
                let add = if sub == 0x10 {
                    match k {
                        0 => 0x18,
                        1 => 0x20,
                        _ => 0,
                    }
                } else {
                    match k {
                        0 => 0x1c,
                        1 => 0x24,
                        2 | 3 => 0x20,
                        _ => 0,
                    }
                };
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, if sub == 0x10 { 2 } else { 3 });
                self.f_124d98(0x800, 1);
                self.fx_pop(regs, 4);
                q + add
            }
            // the inline request for the player of the fighter *a (none: 0); the current fighter record *b
            0x12 => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, self.ram.r32(q));
                let v = self.ram.r32(a);
                if v != 0 {
                    self.ram.w32(G + 0x1ac, (self.ram.ri16(v + 0xc) as i32 + 1) as u32);
                }
                self.ram.w32(FX_FIGHTER, self.ram.r32(b));
                self.f_124d98(0x800, 1);
                q + 8
            }
            // the inline request for the player *a, the fighter *b, with popped words by the inline kind
            0x13 => {
                let s2 = self.fx_sp(regs);
                let (a, b, q) = self.operand2(ctx, regs, ip);
                self.fx_player(ip, a);
                self.ram.w32(G + 0x1b0, self.ram.r32(q));
                let s1 = self.ram.r32(b);
                self.ram.w32(G + 0x1d0, s1);
                match self.ram.r32(q + 4) {
                    0 => self.ram.w32(0x001f_4228, self.ram.r32(s2)),
                    1 => {
                        let m = self.fx_bone(s1, self.ram.r32(s2));
                        self.ram.w32(0x001f_4238, m);
                    }
                    2 => {
                        self.fx_facing(s1);
                        let m = self.fx_bone(s1, self.ram.r32(s2));
                        self.ram.w32(0x001f_4238, m);
                    }
                    3 => {
                        self.ram.w32(G + 0x1b8, self.ram.r32(s2));
                        let m = self.fx_bone(s1, self.ram.r32(s2));
                        self.ram.w32(G + 0x1c8, m);
                    }
                    _ => {}
                }
                self.f_124d98(0x800, 1);
                self.fx_pop(regs, 4);
                q + 8
            }
            0x14 => {
                let s2 = self.fx_sp(regs);
                let (a, b, q) = self.operand2(ctx, regs, ip);
                self.fx_player(ip, a);
                self.ram.w32(G + 0x1b0, self.ram.r32(q));
                let s1 = self.ram.r32(b);
                self.ram.w32(G + 0x1d0, s1);
                let w = |m: &Self, k: u32| m.ram.r32(s2 + 4 * k);
                match self.ram.r32(q + 4) {
                    0 => {
                        self.ram.w32(G + 0x1b8, w(self, 1));
                        self.ram.w32(G + 0x1bc, w(self, 0));
                    }
                    1 => {
                        let m = self.fx_bone(s1, w(self, 1));
                        self.ram.w32(G + 0x1c8, m);
                        let m = self.fx_bone(s1, w(self, 0));
                        self.ram.w32(G + 0x1cc, m);
                    }
                    2 => {
                        let m = self.fx_bone(s1, w(self, 1));
                        self.ram.w32(G + 0x1c8, m);
                        self.ram.w32(G + 0x1b8, w(self, 0));
                    }
                    3 => {
                        let m = self.fx_bone(s1, w(self, 1));
                        self.ram.w32(G + 0x1c8, m);
                        self.ram.w32(G + 0x1d8, w(self, 0));
                    }
                    4 => {
                        self.ram.w32(G + 0x1d8, w(self, 1));
                        self.ram.w32(G + 0x1dc, w(self, 0));
                    }
                    5 => {
                        let m = self.fx_bone(s1, w(self, 1));
                        self.ram.w32(G + 0x1c8, m);
                        self.ram.w32(G + 0x1c4, w(self, 0));
                        self.ram.copy(G, m + 0x30, 16);
                    }
                    _ => {}
                }
                self.f_124d98(0x800, 1);
                self.fx_pop(regs, 8);
                q + 8
            }
            0x15 => {
                let s2 = self.fx_sp(regs);
                let (a, b, q) = self.operand2(ctx, regs, ip);
                self.fx_player(ip, a);
                self.ram.w32(G + 0x1b0, self.ram.r32(q));
                let s1 = self.ram.r32(b);
                self.ram.w32(G + 0x1d0, s1);
                let w = |m: &Self, k: u32| m.ram.r32(s2 + 4 * k);
                match self.ram.r32(q + 4) {
                    0 => {
                        self.ram.w32(G + 0x1b8, w(self, 2));
                        self.ram.w32(G + 0x1d8, w(self, 1));
                        self.ram.w32(G + 0x1dc, w(self, 0));
                    }
                    1 => {
                        let m = self.fx_bone(s1, w(self, 2));
                        self.ram.w32(G + 0x1c8, m);
                        self.ram.w32(G + 0x1b8, w(self, 1));
                        self.ram.w32(G + 0x1bc, w(self, 0));
                    }
                    2 => {
                        let m = self.fx_bone(s1, w(self, 2));
                        self.ram.w32(G + 0x1c8, m);
                        self.ram.w32(G + 0x1b8, w(self, 1));
                        self.ram.w32(G + 0x1d8, w(self, 0));
                    }
                    3 => {
                        let m = self.fx_bone(s1, w(self, 2));
                        self.ram.w32(G + 0x1c8, m);
                        let m = self.fx_bone(s1, w(self, 1));
                        self.ram.w32(G + 0x1cc, m);
                        self.ram.w32(G + 0x1b8, w(self, 0));
                    }
                    4 => {
                        self.ram.w32(G + 0x1b8, w(self, 2));
                        self.ram.w32(G + 0x1bc, w(self, 1));
                        self.ram.w32(G + 0x1d8, w(self, 0));
                    }
                    _ => {}
                }
                self.f_124d98(0x800, 1);
                self.fx_pop(regs, 0xc);
                q + 8
            }
            0x16 => {
                let s1 = self.fx_sp(regs);
                let (a, b, q) = self.operand2(ctx, regs, ip);
                self.fx_player(ip, a);
                self.ram.w32(G + 0x1b0, self.ram.r32(q));
                let f = self.ram.r32(b);
                self.ram.w32(G + 0x1d0, f);
                let w = |m: &Self, k: u32| m.ram.r32(s1 + 4 * k);
                match self.ram.r32(q + 4) {
                    0 => {
                        let m = self.fx_bone(f, w(self, 3));
                        self.ram.w32(G + 0x1c8, m);
                        self.ram.w32(G + 0x1b8, w(self, 2));
                        self.ram.w32(G + 0x1d8, w(self, 1));
                        self.ram.w32(G + 0x1dc, w(self, 0));
                    }
                    1 => {
                        let m = self.fx_bone(f, w(self, 3));
                        self.ram.w32(G + 0x1c8, m);
                        self.ram.w32(G + 0x1b8, w(self, 2));
                        self.ram.w32(G + 0x1bc, w(self, 1));
                        self.ram.w32(G + 0x1d8, w(self, 0));
                    }
                    _ => {}
                }
                self.f_124d98(0x800, 1);
                self.fx_pop(regs, 0x10);
                q + 8
            }
            // *a = the player of *b + 1
            0x17 => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let v = (self.ram.ri16(b) as i32 + 1) as u32;
                self.ram.w32(a, v);
                self.ram.w32(regs + super::vm::T_RESULT, self.ram.r32(a));
                q
            }
            // request 4: at the fighter *a's bone, along the inline angles (by the inline kind)
            0x18 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                let s1 = self.ram.r32(a);
                let s2 = self.fx_bone(s1, self.ram.r32(p));
                let flip = |m: &Self| m.ram.r32(m.ram.r32(s1 + 0x114)) & 4 != 0;
                let mut p = p;
                match self.ram.r32(p + 4) {
                    0 | 1 => {
                        self.ram.copy(G, s2 + 0x30, 16);
                        if self.ram.r32(p + 4) == 1 {
                            let y = self.ram.r32(s1 + 0x15c);
                            self.ram.w32(G + 4, y);
                        }
                        self.ram.w32(G + 0x1b8, self.ram.r32(p + 8));
                        self.ram.w32(G + 0x1d8, self.ram.r32(p + 0xc));
                        let mut v = [Self::fx_angle(self.ram.r32(p + 0x10)), Self::fx_angle(self.ram.r32(p + 0x14)), 0.0, 1.0];
                        if flip(self) {
                            v[1] = -v[1];
                        }
                        let d = self.fx_turned(s1, v);
                        self.ram.wv4(G + 0x10, d);
                        p += 0x18;
                    }
                    2 => {
                        let mut v = [90.0, Self::fx_angle(self.ram.r32(p + 0x18)), 0.0, 0.0];
                        if flip(self) {
                            v[1] = -v[1];
                        }
                        let d = self.fx_turned(s1, v);
                        let k = self.ram.rf32(p + 0x1c);
                        let o = self.ram.rv4(s2 + 0x30);
                        let r: [f32; 4] = std::array::from_fn(|i| o[i] + d[i] * k);
                        self.ram.wv4(G, r);
                        let y = self.ram.r32(s1 + 0x15c);
                        self.ram.w32(G + 4, y);
                        self.ram.w32(G + 0x1b8, self.ram.r32(p + 8));
                        self.ram.w32(G + 0x1d8, self.ram.r32(p + 0xc));
                        let mut v = [Self::fx_angle(self.ram.r32(p + 0x10)), Self::fx_angle(self.ram.r32(p + 0x14)), 0.0, 1.0];
                        if flip(self) {
                            v[1] = -v[1];
                        }
                        let d = self.fx_turned(s1, v);
                        self.ram.wv4(G + 0x10, d);
                        p += 0x20;
                    }
                    _ => {}
                }
                self.ram.w32(G + 0x1d0, s1);
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, 4);
                self.f_124d98(0x800, 1);
                p
            }
            // request 5 for the fighter *a with the inline words
            0x19 => {
                let (a, p) = self.operand1(ctx, regs, ip);
                self.ram.w32(G + 0x1d0, self.ram.r32(a));
                self.ram.w32(G + 0x1b8, self.ram.r32(p));
                self.ram.w32(G + 0x1bc, self.ram.r32(p + 4));
                self.ram.w32(G + 0x1d8, self.ram.r32(p + 8));
                self.ram.w32(G + 0x1dc, self.ram.r32(p + 0xc));
                self.ram.w32(G + 0x1ac, 0);
                self.ram.w32(G + 0x1b0, 5);
                self.f_124d98(0x800, 1);
                p + 0x10
            }
            // an effect task of kind 7 following the object *a's model set (*b records, work size popped)
            0x1a => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let spp = self.fx_sp(regs);
                let o = self.ram.r32(a);
                let s3 = self.ram.r32(b);
                // Four-player effects can outlive their source object. Do not follow a stale
                // address through a RAM mirror or dispatch the effect with work at address 0.
                let Some((s4, bytes)) = fx_follow_layout(&self.ram, o, s3, self.ram.r32(spp)) else {
                    self.set_result(regs, 0);
                    self.fx_pop(regs, 4);
                    return Some(q + 4);
                };
                let t = self.f_1248ac(0x19, FX_TASK, 0x100);
                if t == 0 {
                    self.set_result(regs, 0);
                    self.fx_pop(regs, 4);
                    return Some(q + 4);
                }
                self.f_1ebac8(t, 0, 0x100);
                self.ram.w32(t, 7);
                self.ram.w32(t + 4, 0);
                self.ram.w32(t + 0xd8, self.ram.r32(o + 0x10));
                let f = self.ram.r32(FX_FIGHTER);
                self.ram.w32(t + 0xa4, f);
                self.ram.w32(t + 0xdc, s3);
                let base = self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c);
                self.ram.w32(t + 0xd0, self.ram.r32(q).wrapping_add(base));
                self.ram.w32(t + 0xe8, 1);
                self.ram.w32(t + 0xec, t + 0xe8);
                self.ram.w32(t + 0xf0, t + 0xe8);
                let al = |v: u32| (v + 0xf) & !0xf;
                let e0 = self.f_123544(FX_POOL, bytes);
                if e0 == 0 {
                    self.f_124cf4(t);
                    self.set_result(regs, 0);
                    self.fx_pop(regs, 4);
                    return Some(q + 4);
                }
                self.ram.w32(t + 0xe0, e0);
                let bc = al(s3.wrapping_mul(0x18)).wrapping_add(e0);
                self.ram.w32(t + 0xbc, bc);
                let size = self.ram.r32(spp);
                let mut a2 = al(s3.wrapping_mul(size)).wrapping_add(bc);
                let mut i: i32 = 0;
                while i < s3 as i32 {
                    let r = (i as u32).wrapping_mul(0x18);
                    let e = self.ram.r32(t + 0xe0);
                    self.ram.w32(r.wrapping_add(e), 1);
                    let d8 = self.ram.r32(t + 0xd8);
                    self.ram.w32(r.wrapping_add(self.ram.r32(t + 0xe0)) + 4, d8);
                    self.ram.w32(r.wrapping_add(self.ram.r32(t + 0xe0)) + 8, o);
                    self.ram.w32(r.wrapping_add(self.ram.r32(t + 0xe0)) + 0x10, a2);
                    let rr = r.wrapping_add(self.ram.r32(t + 0xe0));
                    self.ram.w32(rr + 0x14, (s4 << 4).wrapping_add(self.ram.r32(rr + 0x10)));
                    let rr = r.wrapping_add(self.ram.r32(t + 0xe0));
                    a2 = (s4 << 4).wrapping_add(self.ram.r32(rr + 0x14));
                    i += 1;
                }
                self.set_result(regs, t);
                self.fx_pop(regs, 4);
                q + 4
            }
            // the inline request for the fighter *a (its player), the word *b and the inline words
            0x1b => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let v = self.ram.r32(a);
                self.ram.w32(G + 0x1ac, (self.ram.ri16(v + 0xc) as i32 + 1) as u32);
                self.ram.w32(G + 0x1b0, self.ram.r32(q));
                self.ram.w32(G + 0x1d0, v);
                self.ram.w32(G + 0x1b8, self.ram.r32(b));
                self.ram.w32(G + 0x1bc, self.ram.r32(q + 4));
                self.ram.w32(G + 0x1c0, self.ram.r32(q + 8));
                self.ram.w32(G + 0x1c4, self.ram.r32(q + 0xc).wrapping_add(self.ram.r32(q + 0x10)));
                self.ram.w32(G + 0x1c8, q + 0xc);
                self.f_124d98(0x800, 1);
                q + 0x24
            }
            // a trail task: *a * *b points (16 bytes each from the pool), *b per segment
            0x1c..=0x1f => {
                let (a, b, q) = self.operand2(ctx, regs, ip);
                let s0 = self.f_1248ac(0x19, FX_TRAIL_TASK, 0x80);
                if s0 == 0 {
                    self.set_result(regs, 0);
                    return Some(q);
                }
                self.f_1ebac8(s0, 0, 0x80);
                self.ram.w32(s0 + 0x40, 0);
                self.ram.w32(s0 + 0x44, 0);
                let n = self.ram.r32(a).wrapping_mul(self.ram.r32(b));
                self.ram.w32(s0 + 0x50, n);
                self.ram.w32(s0 + 0x58, self.ram.r32(b));
                self.ram.wf32(s0 + 0x64, 1.0);
                self.ram.wf32(s0 + 0x68, 1.0);
                self.ram.w32(s0 + 0x74, s0 + 0x78);
                let p = self.f_123544(FX_POOL, n << 4);
                self.ram.w32(s0 + 0x4c, p);
                self.set_result(regs, s0);
                q
            }
            _ => return None,
        })
    }
}

// ---- op 2a

impl Machine {
    /// A stack frame of `n` bytes on the stack buffers (the word at 0x1fffff0, as `prog`'s files keep them): its
    /// address (op 2a's stack locals passed by address).
    fn a2_frame(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(0x01ff_fff0);
        if sp == 0 {
            sp = 0x01ff_f000;
        }
        sp = (sp - n) & !0xf;
        self.ram.w32(0x01ff_fff0, sp);
        sp
    }

    /// The stack frame at `sp` (of `n` bytes) given back.
    fn a2_unframe(&mut self, sp: u32, n: u32) {
        self.ram.w32(0x01ff_fff0, sp + n);
    }

    /// The model object `obj`'s motion slot `part`'s matrix (0x16e40c's index into the object's matrices at +0x1c).
    fn a2_joint(&mut self, obj: u32, part: u32) -> u32 {
        let k = self.f_16e40c(obj, part);
        (k << 6).wrapping_add(self.ram.r32(obj + 0x1c))
    }

    /// A fighter's voice number: a number of the form 0x2xx is made the fighter's own (its character's number at +4
    /// times 0x100 added).
    fn a2_voice(&self, f: u32, n: u32) -> u32 {
        if n & 0xf00 == 0x200 {
            n.wrapping_add(((self.ram.ri16(f + 4) as i32) << 8) as u32)
        } else {
            n
        }
    }

    /// The vector `v` written to a fresh 16-byte stack local, 0x170454 called with the model object `obj` and it.
    fn a2_place(&mut self, obj: u32, v: [f32; 4]) {
        let sp = self.a2_frame(0x10);
        self.ram.wv4(sp, v);
        self.f_170454(obj, sp);
        self.a2_unframe(sp, 0x10);
    }

    /// Op 2a.17's ending after a voice of the fighter `f`: the fight flow's 0x1f421c set to 3 (character 0) or 4
    /// (character 1), message 0x800 to the tasks until one takes it, 0x1f4228 cleared.
    fn a2_voice_end(&mut self, f: u32) {
        let c = self.ram.ri16(f + 4);
        if c == 0 {
            self.ram.w32(0x001f_421c, 3);
        } else if c == 1 {
            self.ram.w32(0x001f_421c, 4);
        }
        self.f_124d98(0x800, 1);
        self.ram.w32(0x001f_4228, 0);
    }

    /// Whether the fighter `f`'s waist (motion slot 3) is more than 300 above the stage's height (0x145984): the
    /// test op 2a.17.09 and 2a.18.04 make for a fighter in the air (+0x12c's sign).
    fn a2_high(&mut self, f: u32) -> bool {
        let m = self.a2_joint(self.ram.r32(f + 0x110), 3);
        let d0 = self.f_1ea918(self.ram.rf32(m + 0x34));
        let g = self.f_145984();
        let d1 = self.f_1ea918(g);
        let d1 = self.f_1e9490(d1, 300.0f64.to_bits());
        (self.f_1e9a78(d0, d1) as i32) > 0
    }

    /// Op 2a: the fighter's script (0x15db50): the fighter whose script it is (the VM block's +0x38) and its
    /// opponent (+0x24): scaled values, the walk speed and direction, conditional skips and waits on the fighters'
    /// states, the position and facing of the fighter's model, health and gauge changes, the speeds, the motion's
    /// timing (+0x114), the voices and the fight flow's messages.
    fn op_2a(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let v = self.ram.r32(ctx + 0x10);
        let f = self.ram.r32(v + 0x38);
        let o = self.ram.r32(f + 0x24);
        let gp_word = 0x0020_d5f0u32;
        let b2 = self.ram.r8(ip + 2);
        Some(match sub {
            // a = b / 256 * 100, b / 32768 * 100, b / 128 (b an integer)
            0..=2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let x = self.ram.ri32(b) as f32;
                let r = match sub {
                    0 => x * 0.003_906_25 * 100.0,
                    1 => x * 3.051_757_8e-5 * 100.0,
                    _ => x * 0.007_812_5,
                };
                self.ram.wf32(a, r);
                next
            }
            // a += b / 256 * 100, b / 32768 * 100 (through doubles)
            3 | 4 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let d0 = self.f_1ea918(self.ram.rf32(a));
                let k = if sub == 3 { 0.003_906_25 } else { 3.051_757_8e-5 };
                let d1 = self.f_1ea918(self.ram.ri32(b) as f32 * k * 100.0);
                let d = self.f_1e9490(d0, d1);
                let r = self.f_1e9d20(d);
                self.ram.wf32(a, r);
                next
            }
            // a = b * a / 128
            5 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let r = self.ram.ri32(b) as f32 * self.ram.rf32(a) * 0.007_812_5;
                self.ram.wf32(a, r);
                next
            }
            // the walk toward a distance (i16 * 16): its speed (byte 2: given, bit 7 the flag 4 of +0x1b0; 0: from
            // the fighter's turn toward it), byte 3 the direction (+0x12c bit 0x8000000)
            6 => {
                let t0 = self.ram.r8(ip + 3);
                let a0 = (self.ram.ri16(ip + 4) as i32) << 4;
                let a1 = a0;
                self.ram.w32(f + 0x1b0, self.ram.r32(f + 0x1b0) & 0xffff_fffb);
                let mut a3: i32 = 0;
                if b2 != 0 {
                    a3 = (b2 & 0x7f) as i32;
                    if b2 & 0x80 != 0 {
                        self.ram.w32(f + 0x1b0, self.ram.r32(f + 0x1b0) | 4);
                    }
                } else {
                    let m = self.ram.r32(self.ram.r32(f + 0x110) + 0x14);
                    let x = self.ram.rf32(m + 0x7c) * self.ram.rf32(0x0020_c0c0);
                    let w = (x as i32).wrapping_add(self.ram.ri32(f + 0x1a0)) as i16 as i32;
                    let w = w.wrapping_abs();
                    let go = if t0 != 0 { a1 < w } else { w < a1 };
                    if go {
                        let mut q = self.ram.ri32(f + 0x21c).wrapping_mul(0xb60);
                        if q < 0 {
                            q += 0xff;
                        }
                        let q = q >> 8;
                        a3 = if q == 0 { 0 } else { a1.wrapping_div(q) };
                    }
                }
                // every path stores the distance (the not-far-enough one in a branch's delay slot)
                self.ram.wi32(f + 0x1e0, a1);
                self.ram.wi32(f + 0x1ec, a3 << 8);
                let w = self.ram.r32(f + 0x12c);
                self.ram.w32(f + 0x12c, if t0 != 0 { w | 0x0800_0000 } else { w & 0xf7ff_ffff });
                let w = self.ram.r32(f + 0x12c);
                self.ram.w32(f + 0x12c, if a3 != 0 { w | 0x2_0000 } else { w & 0xfffd_ffff });
                ip + 8
            }
            // a conditional skip of byte 3 more bytes on a fighter's form, the last result or the beast state
            7 => {
                self.f_1693e0(ctx, regs, ip);
                let n = self.ram.r8(ip + 3) as u32;
                let state = |m: &Self, x: u32| m.ram.ri16(x + 0x12) as i32 / 16 == 3;
                let skip = match b2 {
                    0 => self.ram.r16(f + 0x12) & 0xf0 == 0,
                    1 => self.ram.r16(f + 0x12) & 0xf0 != 0,
                    2 => self.ram.r16(o + 0x12) & 0xf0 == 0,
                    3 => self.ram.r16(o + 0x12) & 0xf0 != 0,
                    4 => true,
                    5 => self.ram.r32(regs + 0x54) == 0,
                    6 => self.ram.r32(regs + 0x54) != 0,
                    7 => self.ram.r16(f + 0x12) & 0xf == 0,
                    8 => self.ram.r16(f + 0x12) & 0xf != 0,
                    9 => self.ram.r16(o + 0x12) & 0xf == 0,
                    10 => self.ram.r16(o + 0x12) & 0xf != 0,
                    11 => state(self, f),
                    12 => state(self, o),
                    13 => !state(self, f),
                    14 => !state(self, o),
                    _ => false,
                };
                ip + 4 + if skip { n } else { 0 }
            }
            // a wait (0: the thread yields) on a fighter's state
            8 => {
                let next = ip + 4;
                match b2 {
                    0 | 1 => {
                        let x = if b2 == 0 { f } else { o };
                        if self.ram.r32(x + 0x12c) & 0x80 != 0 {
                            0
                        } else {
                            next
                        }
                    }
                    2 | 4 => {
                        if b2 == 2 && self.ram.r32(f + 0x12c) & 0x28 != 0 {
                            return Some(next);
                        }
                        if b2 == 4 && self.ram.r32(f + 0x2ac) == 0 {
                            return Some(next);
                        }
                        if self.ram.r32(self.ram.r32(f + 0x114)) & 2 == 0 {
                            0
                        } else {
                            next
                        }
                    }
                    3 => {
                        let m = self.a2_joint(self.ram.r32(f + 0x110), 3);
                        let y = self.ram.rf32(f + 0x15c);
                        let d0 = self.f_1ea918(y - self.ram.rf32(m + 0x34));
                        let d1 = self.f_1ea918(self.ram.rf32(f + 0x15c));
                        let d1 = self.f_1e9490(d1, 90.0f64.to_bits());
                        if (self.f_1e9a78(d0, d1) as i32) < 1 {
                            next
                        } else {
                            0
                        }
                    }
                    5 => {
                        if self.ram.r32(f + 0x12c) & 0x28 != 0 {
                            return Some(next);
                        }
                        if 0 < self.ram.ri32(f + 0x278) {
                            next
                        } else {
                            0
                        }
                    }
                    _ => next,
                }
            }
            // the fighter's model placed (0x170454) at a point made of the two i16 values (/ 256 * 100), then its
            // position read back into +0x180 (0x170540)
            9 => {
                let p = ip + 4;
                let f20 = self.ram.ri16(p) as i32 as f32 * 0.003_906_25 * 100.0;
                let f21 = self.ram.ri16(p + 2) as i32 as f32 * 0.003_906_25 * 100.0;
                let obj = self.ram.r32(f + 0x110);
                let pos = self.ram.rv4(f + 0x180);
                let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
                // the sine table (gp - 0x7a1c): 0x4000 words of a turn
                let tab = self.ram.r32(0x0020_c4d4);
                let place: Option<(u32, [f32; 4])> = match b2 {
                    0 => Some((obj, [f20, self.ram.rf32(f + 0x15c), f21, 1.0])),
                    1 => Some((obj, add(pos, [f20, 0.0, f21, 0.0]))),
                    2 => {
                        let opos = self.ram.rv4(o + 0x180);
                        Some((self.ram.r32(o + 0x110), add(opos, [f20, 0.0, f21, 0.0])))
                    }
                    3 => {
                        let k3 = self.f_16e40c(obj, 3);
                        let k1 = self.f_16e40c(obj, 1);
                        let mats = self.ram.r32(obj + 0x1c);
                        let m = (k3 << 6).wrapping_add(mats);
                        let x = self.ram.rf32(m + 0x30);
                        let y = self.ram.rf32(m + 0x34) - f21;
                        let z = self.ram.rf32(m + 0x38);
                        let parts = self.ram.r32(obj + 0x14);
                        let s0 = k1.wrapping_mul(0xb0).wrapping_add(parts);
                        let d = self.f_1ea918(f21);
                        let d = self.f_1e94e8(100.0f64.to_bits(), d);
                        let r = self.f_1e9d20(d);
                        self.ram.wf32(s0 + 0x50, r);
                        self.ram.w32(k1.wrapping_mul(0xb0).wrapping_add(self.ram.r32(obj + 0x14)) + 0x54, 0);
                        self.ram.w32(k1.wrapping_mul(0xb0).wrapping_add(self.ram.r32(obj + 0x14)) + 0x58, 0);
                        for off in [0x50, 0x54, 0x58] {
                            let q = k3.wrapping_mul(0xb0).wrapping_add(self.ram.r32(self.ram.r32(f + 0x110) + 0x14));
                            self.ram.w32(q + off, 0);
                        }
                        let s0 = self.ram.r32(self.ram.r32(f + 0x114) + 8);
                        let d = self.f_1ea918(f21);
                        let d = self.f_1e94e8(100.0f64.to_bits(), d);
                        let r = self.f_1e9d20(d);
                        self.ram.wf32(s0 + 0xc0, r);
                        for off in [0xc4, 0xc8, 0x200, 0x204, 0x208] {
                            let q = self.ram.r32(self.ram.r32(f + 0x114) + 8);
                            self.ram.w32(q + off, 0);
                        }
                        Some((self.ram.r32(f + 0x110), [x, y, z, 1.0]))
                    }
                    4 => {
                        let y = self.ram.rf32(f + 0x15c);
                        let lim = (self.ram.rf32(f + 0x184) - y) - self.ram.rf32(0x0020_c0c4);
                        if f20 < lim {
                            let mut q = pos;
                            q[1] = f20 + y;
                            Some((obj, q))
                        } else {
                            None
                        }
                    }
                    5 | 9 => {
                        let mut go = true;
                        if b2 == 5 {
                            let d = self.f_1ea918(self.ram.rf32(f + 0x184) - self.ram.rf32(f + 0x15c));
                            go = (self.f_1e9a78(d, (-25.0f64).to_bits()) as i32) >= 0;
                        }
                        if go {
                            let mut q = self.ram.rv4(f + 0x180);
                            q[1] = f20 + self.ram.rf32(f + 0x15c);
                            Some((obj, q))
                        } else {
                            None
                        }
                    }
                    6 => {
                        let mut q = self.ram.rv4(f + 0x160);
                        q[1] += f20;
                        Some((obj, q))
                    }
                    7 => {
                        let mut q = pos;
                        let m = self.a2_joint(obj, 3);
                        q[0] = self.ram.rf32(m + 0x30);
                        let m = self.a2_joint(self.ram.r32(f + 0x110), 3);
                        q[2] = self.ram.rf32(m + 0x38);
                        Some((self.ram.r32(f + 0x110), q))
                    }
                    8 => {
                        let a = (self.ram.ri16(p) as i32).wrapping_shl(4).wrapping_add(self.ram.ri32(f + 0x194));
                        let n = 2i32.wrapping_sub(a);
                        let c = self.ram.rf32(((((n >> 2) + 0x1000) & 0x3fff) as u32 * 4).wrapping_add(tab));
                        let s = self.ram.rf32(((n as u32) & 0xfffc).wrapping_add(tab));
                        let pos = self.ram.rv4(f + 0x180);
                        Some((obj, add(pos, [f21 * c, 0.0, f21 * s, 0.0])))
                    }
                    10 => {
                        let a = (self.ram.ri16(p) as i32).wrapping_shl(4).wrapping_add(self.ram.ri32(f + 0x194).wrapping_add(self.ram.ri32(f + 0x198))).wrapping_add(2);
                        let s = -self.ram.rf32(((a as u32) & 0xfffc).wrapping_add(tab)) * f21;
                        let c = -self.ram.rf32(((((a >> 2) + 0x1000) & 0x3fff) as u32 * 4).wrapping_add(tab)) * f21;
                        let pos = self.ram.rv4(f + 0x180);
                        Some((obj, add(pos, [s, 0.0, c, 0.0])))
                    }
                    _ => None,
                };
                if let Some((who, q)) = place {
                    self.a2_place(who, q);
                }
                self.f_170540(self.ram.r32(f + 0x110), f + 0x180);
                ip + 8
            }
            // the fighter's model turned (0x1702bc) to a direction made of the i16 value (* 16), then its facing
            // read back into +0x194 and +0x190
            10 => {
                let s2 = (self.ram.ri16(ip + 4) as i32).wrapping_shl(4);
                let obj = self.ram.r32(f + 0x110);
                let rd = |m: &Self, off: u32| m.ram.ri32(f + off);
                match b2 {
                    0 => self.f_1702bc(obj, s2 as u32),
                    1 => self.f_1702bc(obj, s2.wrapping_add(rd(self, 0x190)) as u32),
                    2 => self.f_1702bc(obj, self.ram.ri32(o + 0x194).wrapping_sub(s2) as u32),
                    3 => self.f_1702bc(obj, rd(self, 0x194).wrapping_add(rd(self, 0x1a0)).wrapping_sub(s2) as u32),
                    5 => self.f_1702bc(obj, rd(self, 0x194).wrapping_add(rd(self, 0x198)).wrapping_sub(s2) as u32),
                    6 => {
                        let d = self.f_121064(f + 0x170) as i32;
                        self.f_1702bc(self.ram.r32(f + 0x110), s2.wrapping_sub(0x4000).wrapping_sub(d) as u32);
                    }
                    7 => {
                        if self.ram.r32(f + 0x12c) & 0x10_0000 == 0 {
                            let base = rd(self, 0x194);
                            let t = rd(self, 0x1a0);
                            let a1 = if t < s2.wrapping_neg() {
                                base.wrapping_sub(s2)
                            } else if s2 < rd(self, 0x1a0) {
                                base.wrapping_add(s2)
                            } else {
                                base.wrapping_add(rd(self, 0x1a0))
                            };
                            self.f_1702bc(self.ram.r32(f + 0x110), a1 as u32);
                        }
                    }
                    4 | 9 => {
                        if b2 == 9 {
                            let mut q = self.ram.rv4(f + 0x180);
                            let m = self.a2_joint(obj, 3);
                            q[0] = self.ram.rf32(m + 0x30);
                            let m = self.a2_joint(self.ram.r32(f + 0x110), 3);
                            q[2] = self.ram.rf32(m + 0x38);
                            self.a2_place(self.ram.r32(f + 0x110), q);
                            self.f_170540(self.ram.r32(f + 0x110), f + 0x180);
                        }
                        let a1 = rd(self, 0x1d4).wrapping_sub(s2.wrapping_sub(0x8000));
                        self.f_1702bc(self.ram.r32(f + 0x110), a1 as u32);
                    }
                    10 => self.f_1702bc(obj, rd(self, 0x190).wrapping_sub(s2) as u32),
                    _ => {}
                }
                let d = self.f_1704f4(self.ram.r32(f + 0x110));
                self.ram.w32(f + 0x194, d);
                let m = self.ram.r32(self.ram.r32(f + 0x110) + 0x14);
                let t = (self.ram.rf32(m + 0x7c) * self.ram.rf32(0x0020_c0c8)) as i32;
                self.ram.wi32(f + 0x190, (d as i32).wrapping_sub(t) as i16 as i32);
                ip + 8
            }
            // byte 2 -3: the motion's flags 0x204 taken from the opponent's, the motion restarted (0x177d3c)
            0xb => {
                if b2 as i8 == -3 {
                    let m = self.ram.r32(f + 0x114);
                    self.ram.w32(m, self.ram.r32(m) & 0xffff_fdfb);
                    let m = self.ram.r32(f + 0x114);
                    let x = self.ram.r32(self.ram.r32(o + 0x114)) & 0x204;
                    self.ram.w32(m, x | self.ram.r32(m));
                    self.f_177d3c(self.ram.r32(f + 0x114));
                }
                ip + 4
            }
            // a timer of the fighter's (i16 * 256): +0x298 (when not negative), +0x2a8, +0x2ac, +0x2a0, +0x2b0
            0xc => {
                let a0 = (self.ram.ri16(ip + 4) as i32) << 8;
                match b2 {
                    0 => {
                        if self.ram.ri32(f + 0x298) >= 0 {
                            self.ram.wi32(f + 0x298, a0);
                        }
                    }
                    1 => self.ram.wi32(f + 0x2a8, a0),
                    2 => self.ram.wi32(f + 0x2ac, a0),
                    3 => self.ram.wi32(f + 0x2a0, a0),
                    4 => self.ram.wi32(f + 0x2b0, a0),
                    _ => {}
                }
                ip + 8
            }
            // the fighter's health (+0x258 up to +0x254 - +0x244) given back: by its last damage (+0x260) * 3 / 10
            // or / 10, by the i16 value scaled by the opponent's and the fighter's rates (with the gauge's
            // +0x268 changes), or by the value; then the fighter's beast form ended (0x133ba0) unless 0x13d6b0
            0xd => {
                let kind = b2 as i8;
                let v1 = self.ram.ri16(ip + 4) as i32;
                let rd = |m: &Self, off: u32| m.ram.ri32(f + off);
                if kind == 0 || kind == 1 {
                    if kind == 0 {
                        self.ram.wi32(f + 0x2a0, rd(self, 0x2a0).wrapping_add(0x200));
                    }
                    let a0 = rd(self, 0x258);
                    if rd(self, 0x244).wrapping_add(a0) <= rd(self, 0x254) {
                        if a0 != 0 {
                            self.ram.wi32(f + 0x260, a0);
                        }
                        let x = rd(self, 0x260).wrapping_abs();
                        let n = if kind == 0 { x.wrapping_mul(3) / 10 } else { x / 10 };
                        if rd(self, 0x298) >= 0 {
                            self.ram.wi32(f + 0x298, (n << 8).wrapping_add(rd(self, 0x298)));
                        }
                        let h = n.wrapping_add(rd(self, 0x258));
                        self.ram.wi32(f + 0x258, h);
                        if rd(self, 0x254) < rd(self, 0x244).wrapping_add(h) {
                            self.ram.wi32(f + 0x258, rd(self, 0x254).wrapping_sub(rd(self, 0x244)));
                        }
                    }
                } else if kind == 2 {
                    let sh = |x: i32| (if x < 0 { x + 0xff } else { x }) >> 8;
                    let a1 = sh(v1.wrapping_mul(self.ram.ri32(o + 0x280)).wrapping_mul(self.ram.ri32(o + 0x824)));
                    let a1 = sh(a1.wrapping_mul(rd(self, 0x828)));
                    let a1 = a1.wrapping_add(rd(self, 0x25c));
                    self.ram.wi32(f + 0x25c, a1 & 0x7f);
                    let a1 = a1 >> 7;
                    if rd(self, 0x298) >= 0 {
                        self.ram.wi32(f + 0x298, a1 << 8);
                    }
                    self.ram.w32(f + 0x2a0, 0);
                    self.ram.wi32(f + 0x258, a1.wrapping_add(rd(self, 0x258)));
                    if self.ram.r16(o + 0x12) & 0xf0 == 0 && rd(self, 0x13c) & 0x8000 == 0 {
                        let g = (a1 / 2).wrapping_mul(0x3c).wrapping_add(self.ram.ri32(o + 0x268));
                        self.ram.wi32(o + 0x268, g);
                    }
                    if self.ram.r16(f + 0x12) & 0xf0 == 0 {
                        self.ram.wi32(f + 0x268, (a1 / 3).wrapping_mul(0x3c).wrapping_add(rd(self, 0x268)));
                    } else {
                        self.ram.wi32(f + 0x268, rd(self, 0x268).wrapping_sub(a1.wrapping_mul(0x78)));
                    }
                } else if kind == 3 {
                    if rd(self, 0x298) >= 0 {
                        self.ram.wi32(f + 0x298, v1 << 8);
                    }
                    self.ram.w32(f + 0x2a0, 0);
                    self.ram.wi32(f + 0x258, v1.wrapping_add(rd(self, 0x258)));
                }
                // the game's mode word (gp - 0x6900): 8 (a training mode) keeps the health full for kinds 0 / 1
                let mode = self.ram.r32(gp_word);
                if mode == 8 && kind < 2 {
                    self.ram.wi32(f + 0x258, rd(self, 0x254).wrapping_add(1));
                }
                if self.ram.r16(f + 0x12) & 0xf0 != 0 {
                    if self.ram.r32(f) & 0x4010 == 0x4010 || self.f_13d6b0(f) == 0 {
                        self.f_133ba0(f, 0, 0);
                    }
                }
                ip + 8
            }
            // the fighter's speed values (+0x1d8, +0x1d4, +0x1dc) from the i16 value
            0xe => {
                let a0 = self.ram.ri16(ip + 4) as i32;
                let x = a0 as f32;
                match b2 {
                    0 => self.ram.wf32(f + 0x1d8, x * self.ram.rf32(f + 0x1d8) * 0.007_812_5),
                    1 => self.ram.wf32(o + 0x1d8, x * self.ram.rf32(o + 0x1d8) * 0.007_812_5),
                    2 => self.ram.wi32(f + 0x1d4, self.ram.ri32(f + 0x194).wrapping_add(a0 << 4)),
                    3 => {
                        let b = self.ram.ri32(f + 0x194).wrapping_add(self.ram.ri32(f + 0x198));
                        self.ram.wi32(f + 0x1d4, b.wrapping_add(a0 << 4));
                    }
                    4 => {
                        self.ram.wf32(f + 0x1dc, x * 0.007_812_5);
                        let f1 = self.ram.rf32(f + 0x1cc);
                        let f2 = self.ram.rf32(f + 0x1d8);
                        let r = if f1 < 0.0 { f2 - f1 } else { f2 + self.ram.rf32(f + 0x1cc) };
                        self.ram.wf32(f + 0x1d8, r);
                        self.ram.w32(f + 0x1cc, 0);
                    }
                    5 => self.ram.wf32(f + 0x1dc, x * 0.007_812_5),
                    6 => self.ram.wf32(f + 0x1d8, x * self.ram.rf32(f + 0x19c) * 0.007_812_5),
                    7 => self.ram.wf32(f + 0x1d8, self.ram.rf32(f + 0x19c) / x),
                    _ => {}
                }
                ip + 8
            }
            // the last result (+0x54) = a fighter's value (byte 3: 0 the fighter, else the opponent) less the i16
            0xf => {
                let who = if self.ram.ri8(ip + 3) == 0 { f } else { o };
                let s1 = self.ram.ri16(ip + 4) as i32;
                let diff = |m: &mut Self, off: u32, k: f32| {
                    let d0 = m.f_1ea918(m.ram.rf32(who + off));
                    let d1 = m.f_1ea918(s1 as f32 * k * 100.0);
                    let d = m.f_1e94e8(d0, d1);
                    m.f_1e9b80(d)
                };
                let r = match b2 {
                    0 => Some(diff(self, 0x184, 0.003_906_25)),
                    1 => Some(diff(self, 0x1c0, 3.051_757_8e-5)),
                    2 => Some(self.ram.ri32(who + 0x220).wrapping_sub(s1) as u32),
                    3 => Some(self.ram.ri32(self.ram.r32(who + 0x114) + 0x24).wrapping_sub(s1) as u32),
                    6 => Some(diff(self, 0x1cc, 3.051_757_8e-5)),
                    7 => Some(self.ram.r32(self.ram.r32(who + 0x114)) & 4),
                    8 => Some(self.ram.ri32(who + 0x2ac).wrapping_sub(s1) as u32),
                    _ => None,
                };
                if let Some(r) = r {
                    self.ram.w32(regs + 0x54, r);
                }
                ip + 8
            }
            // the last result (+0x54) = a test of a fighter's state (byte 3: 0 the fighter, else the opponent)
            0x10 => {
                let who = if self.ram.ri8(ip + 3) == 0 { f } else { o };
                let next = ip + 4;
                match b2 {
                    0 | 1 => {
                        self.ram.w32(regs + 0x54, 0);
                        let m = self.a2_joint(self.ram.r32(who + 0x110), 3);
                        let d0 = self.f_1ea918(self.ram.rf32(m + 0x34));
                        let d1 = self.f_1ea918(self.ram.rf32(f + 0x15c));
                        let d1 = self.f_1e9490(d1, (-250.0f64).to_bits());
                        if (self.f_1e9a78(d0, d1) as i32) < 0 {
                            return Some(next);
                        }
                        if self.ram.r32(who + 0x12c) & 0x100_0000 == 0 {
                            return Some(next);
                        }
                        if b2 == 0 && self.ram.r32(who + 0x13c) & 4 != 0 {
                            return Some(next);
                        }
                        self.ram.w32(regs + 0x54, 1);
                    }
                    2 => {
                        let r = self.ram.ri32(who + 0x128) < 0 && self.ram.r32(who + 0x274) != 0;
                        self.ram.w32(regs + 0x54, r as u32);
                    }
                    3 => {
                        let mut r = false;
                        if self.ram.ri32(who + 0x128) < 0 {
                            if self.ram.r32(who + 0x274) != 0 {
                                self.ram.w32(regs + 0x54, 0);
                                return Some(next);
                            }
                            r = self.ram.r32(who + 0x270) != 0;
                        }
                        self.ram.w32(regs + 0x54, r as u32);
                    }
                    4 => {
                        let r = self.ram.ri32(who + 0x128) < 0 && 0 < self.ram.ri32(who + 0x278);
                        self.ram.w32(regs + 0x54, r as u32);
                    }
                    5 => {
                        let a0 = self.ram.r32(who + 0x128);
                        let r = a0 & 0x800 == 0 && a0 & 0x0803_0000 != 0;
                        self.ram.w32(regs + 0x54, r as u32);
                    }
                    _ => {}
                }
                next
            }
            // a jump (code offset in the next word) unless a random byte is under byte 2
            0x11 => {
                let r = self.f_1ebc38() as i32;
                if (((r >> 8) & 0xff) as u32) < b2 as u32 {
                    return Some(ip + 8);
                }
                self.ram.r32(ip + 4).wrapping_add(self.ram.r32(v + 0x5c))
            }
            // a jump (code offset in the next word) when the fighter is a beast or 0x13d6a0 says so
            0x12 => {
                if self.ram.r16(f + 0x12) & 0xf0 == 0 && self.f_13d6a0(f) == 0 {
                    return Some(ip + 8);
                }
                self.ram.r32(ip + 4).wrapping_add(self.ram.r32(v + 0x5c))
            }
            // byte 2 into the fighter's input record's last entry (+0x792 + (+0x7d4 - 1) * 2)
            0x13 => {
                let k = (self.ram.ri16(f + 0x7d4) as i32 - 1) as u32;
                self.ram.w16(f.wrapping_add(k.wrapping_mul(2)) + 0x792, b2 as u16);
                ip + 4
            }
            // the fighter's movement targets and speeds (+0x1b4..+0x1cc) from two i16 values
            0x14 => {
                let s1 = self.ram.ri16(ip + 4) as i32;
                let s2 = self.ram.ri16(ip + 6) as i32;
                let q = 3.051_757_8e-5f32;
                match b2 {
                    0 | 11 => {
                        let base = if b2 == 0 { 0 } else { self.ram.ri32(f + 0x1a0) };
                        self.ram.wi32(f + 0x1b4, (s1 << 4).wrapping_add(base));
                        self.ram.wf32(f + 0x1b8, s2 as f32 * q * 100.0);
                    }
                    1 => {
                        self.ram.wi32(f + 0x1c8, s1 << 4);
                        self.ram.wf32(f + 0x1cc, s2 as f32 * q * 100.0);
                    }
                    2 => {
                        self.ram.wf32(f + 0x1c0, s1 as f32 * q * 100.0);
                        self.ram.wf32(f + 0x1c4, s2 as f32 * q * 100.0);
                    }
                    3 => self.ram.wf32(f + 0x1bc, s1 as f32 * q * 100.0),
                    4 => {
                        self.ram.w32(f + 0x1c8, self.ram.r32(f + 0x1a0));
                        let f12 = s1 as f32 * 0.003_906_25 * 100.0;
                        let f0 = self.ram.rf32(f + 0x1a8);
                        if f12 < f0 {
                            let d0 = self.f_1ea918(f12);
                            let d1 = self.f_1e9ac8(s2 as u32);
                            let d = self.f_1e97f8(d0, d1);
                            let r = self.f_1e9d20(d);
                            self.ram.wf32(f + 0x1cc, r);
                        } else {
                            self.ram.wf32(f + 0x1cc, f0 / s2 as f32);
                        }
                    }
                    5 => {
                        let a = (s1 << 4).wrapping_add(self.ram.ri32(f + 0x198)) as i16 as i32;
                        self.ram.wi32(f + 0x1c8, a);
                        self.ram.wf32(f + 0x1cc, s2 as f32 * q * 100.0);
                    }
                    6 => self.ram.wi32(f + 0x1c8, s1 << 4),
                    7 => self.ram.wf32(f + 0x1c4, s1 as f32 * q * 100.0),
                    8 | 9 => {
                        let d0 = self.f_1ea918(self.ram.rf32(f + 0x1cc));
                        let d1 = self.f_1ea918(s1 as f32 * q * 100.0);
                        let d = self.f_1e9490(d0, d1);
                        let r = self.f_1e9d20(d);
                        self.ram.wf32(f + 0x1cc, r);
                        if b2 == 9 {
                            let d = self.f_1ea918(r);
                            if (self.f_1e9a78(d, 12.5f64.to_bits()) as i32) > 0 {
                                self.ram.wf32(f + 0x1cc, 12.5);
                            } else {
                                let d = self.f_1ea918(self.ram.rf32(f + 0x1cc));
                                if (self.f_1e9a78(d, (-3.906_25f64).to_bits()) as i32) < 0 {
                                    self.ram.wf32(f + 0x1cc, -3.906_25);
                                }
                            }
                        }
                    }
                    10 => self.ram.wf32(f + 0x1cc, s1 as f32 * self.ram.rf32(f + 0x1cc) * 0.007_812_5),
                    _ => {}
                }
                ip + 8
            }
            // the motion's timing (+0x114): its speed, a restart at a key, the blend times to the next keys
            // (0x131724 / 0x13176c), waits on its time, the last result its frame
            0x15 => {
                let next = ip + 8;
                let mut s2 = self.ram.ri16(ip + 4) as i32;
                let mo = self.ram.r32(f + 0x114);
                let blend_one = |m: &mut Self, s2: i32| {
                    let mo = m.ram.r32(f + 0x114);
                    let k = m.f_1787c4(mo, m.ram.rf32(mo + 0x10));
                    let s0 = m.ram.r32(f + 0x114);
                    let t = m.f_17882c(s0, k.wrapping_add(1));
                    m.f_131724(f, s2 as u32, m.ram.rf32(s0 + 0x10), t);
                };
                let blend_two = |m: &mut Self, s2: i32| {
                    let mo = m.ram.r32(f + 0x114);
                    let k = m.f_1787c4(mo, m.ram.rf32(mo + 0x10));
                    let a = m.f_17882c(m.ram.r32(f + 0x114), k.wrapping_add(1));
                    let b = m.f_17882c(m.ram.r32(f + 0x114), k.wrapping_add(2));
                    m.f_13176c(f, s2 as u32, a, b);
                };
                match b2 {
                    0 => self.ram.wf32(mo + 0x18, s2 as f32 / 60.0),
                    1 => {
                        let f20 = self.f_17882c(mo, s2 as u32);
                        let m = self.ram.r32(f + 0x114);
                        self.ram.w32(m, self.ram.r32(m) | 0x40);
                        let m = self.ram.r32(f + 0x114);
                        if self.ram.r32(m) & 0x80 == 0 {
                            self.f_1782f4(m);
                        }
                        self.f_177d3c(self.ram.r32(f + 0x114));
                        let m = self.ram.r32(f + 0x114);
                        let t = f20 - self.ram.rf32(0x0020_c0cc);
                        self.ram.wf32(m + 0x10, t);
                        self.ram.wf32(m + 0x1c, t);
                        let t = self.f_17882c(self.ram.r32(f + 0x114), (s2 + 1) as u32);
                        self.ram.wf32(self.ram.r32(f + 0x114) + 0x18, t);
                    }
                    2 | 7 => {
                        if b2 == 2 {
                            s2 = self.ram.ri32(f + 0x294);
                        }
                        blend_one(self, s2);
                    }
                    4 => {
                        let t = (self.ram.rf32(f + 0x1d8) / 200.0 + s2 as f32) as i32;
                        blend_one(self, if t < 0x10 { t } else { 0xf });
                    }
                    3 | 5 | 6 => {
                        if b2 == 5 {
                            s2 = self.ram.ri32(f + 0x29c);
                        } else if b2 == 6 {
                            s2 = self.ram.ri32(f + 0x294);
                        }
                        blend_two(self, s2);
                    }
                    8 => {
                        let t = self.f_17882c(mo, s2 as u32);
                        let m = self.ram.r32(f + 0x114);
                        if self.ram.rf32(m + 0x10) + self.ram.rf32(0x0020_c0d0) < t {
                            return Some(0);
                        }
                    }
                    9 | 10 => {
                        // the program hands 0x179fc4 the time as a double in a0, but the function reads f12, which
                        // still holds the time
                        let t = self.ram.rf32(self.ram.r32(f + 0x114) + 0x10);
                        let _ = self.f_1ea918(t);
                        let n = self.f_179fc4(t) as i32;
                        if b2 == 9 {
                            if n < s2 {
                                return Some(0);
                            }
                        } else {
                            self.ram.wi32(regs + 0x54, n.wrapping_sub(s2));
                        }
                    }
                    _ => {}
                }
                next
            }
            // the fighter's four values +0x7f4..+0x800 (one, or all four, from the i16 values)
            0x16 => {
                self.f_1699d0(ctx, regs, ip);
                let a0 = self.ram.ri16(ip + 4) as i32;
                let a3 = self.ram.ri16(ip + 6) as i32;
                let a2 = self.ram.ri16(ip + 8) as i32;
                let a1 = self.ram.ri16(ip + 10) as i32;
                match b2 {
                    0 => self.ram.wi32(f + 0x7f4, a0),
                    1 => self.ram.wi32(f + 0x7f8, a0),
                    2 => self.ram.wi32(f + 0x7fc, a0),
                    3 => self.ram.wi32(f + 0x800, a0),
                    4 => {
                        self.ram.wi32(f + 0x7f4, a0);
                        self.ram.wi32(f + 0x7f8, a3);
                        self.ram.wi32(f + 0x7fc, a2);
                        self.ram.wi32(f + 0x800, a1);
                    }
                    _ => {}
                }
                ip + 12
            }
            // a voice of a fighter (byte 3: 0 the fighter, else the opponent) and the fight flow's messages
            0x17 => {
                self.f_1696b4(ctx, regs, ip);
                let s1 = if self.ram.ri8(ip + 3) == 0 { f } else { o };
                let s2 = self.ram.ri16(ip + 4) as i32;
                let s3 = self.ram.ri16(ip + 6) as i32;
                let next = ip + 8;
                match b2 {
                    0 => {
                        let n = self.a2_voice(s1, s2 as u32);
                        self.f_1c5128(0x300, n);
                    }
                    1 => {
                        let v1 = self.ram.ri32(s1 + 0x80c);
                        let pick = |m: &Self, a: u32, b: u32, c: u32| match m.ram.r32(s1 + 0x138) & 0x340 {
                            0x100 => Some(b),
                            0x40 => Some(a),
                            0x200 => Some(c),
                            _ => None,
                        };
                        let n = if v1 == 0x100 {
                            pick(self, 0x100, 0x101, 0x102)
                        } else if v1 == 0x10b {
                            pick(self, 0x10b, 0x10c, 0x10d)
                        } else if v1 == -1 {
                            None
                        } else {
                            let a2 = self.ram.r32(s1 + 0x80c);
                            Some(if a2 & 0xf00 == 0x200 { self.a2_voice(s1, a2) } else { self.ram.r32(s1 + 0x80c) })
                        };
                        match n {
                            Some(n) => {
                                self.f_1c5128(0x300, n);
                            }
                            None => return Some(next),
                        }
                    }
                    2 => self.ram.wi32(self.ram.r32(s1 + 0x24) + 0x80c, s2),
                    3 => self.ram.wi32(s1 + 0x810, s2),
                    4 => self.ram.wi32(s1 + 0x814, s3 << 8),
                    5 | 8 => {
                        let s0 = if b2 == 5 { self.f_132340(s1) } else { self.f_132370(s1) } as i32;
                        if s0 < 0 {
                            return Some(next);
                        }
                        let n = self.a2_voice(s1, s0 as u32);
                        self.f_1c5128(0x300, n);
                        if b2 == 8 {
                            // the same voice again, 4 frames late (0x15f9fc / 0x15fa14)
                            let n = self.a2_voice(s1, s0 as u32);
                            self.f_1c5128_4(0x300, n, 0x7f00, 4);
                        }
                        self.a2_voice_end(s1);
                    }
                    7 => self.f_145634((s2 + 1) as u32),
                    9 => {
                        let high = self.ram.ri32(f + 0x12c) < 0 && self.a2_high(f);
                        if !high {
                            self.f_1c5128(0x300, if s2 == 0 { 0x108 } else { 0x109 });
                        }
                        let mode = self.ram.r32(gp_word);
                        if mode == 8 && self.ram.r32(f + 0x128) & 0x0800_0000 != 0 {
                            self.ram.wi32(s1 + 0x258, self.ram.ri32(s1 + 0x254).wrapping_add(1));
                        }
                    }
                    10 => {
                        // its delay: (the i16 * 256) / the fighter's rate +0x21c frames (0x15fb90)
                        let d = self.ram.ri32(f + 0x21c);
                        let delay = if d == 0 { 0 } else { (s3 << 8).wrapping_div(d) };
                        let n = self.a2_voice(s1, s2 as u32);
                        self.f_1c5128_4(0x300, n, 0x7f00, delay as u32);
                    }
                    11 => {
                        if self.ram.r32(f + 0x130) & 2 != 0 {
                            return Some(next);
                        }
                        let s0 = self.f_132454(s1, s2 as u32) as i32;
                        if s0 >= 0 {
                            self.ram.wi32(s1 + 0x804, s0);
                            self.ram.wi32(s1 + 0x808, s3 << 8);
                        }
                    }
                    _ => {}
                }
                next
            }
            // the fight flow's camera and replay messages (0x142bbc, 0x145664, 0x145634) unless +0x130 bit 2
            0x18 => {
                let a0 = self.ram.ri16(ip + 4) as i32;
                let next = ip + 8;
                if self.ram.r32(f + 0x130) & 2 != 0 {
                    return Some(next);
                }
                let k = self.ram.ri32(f + 0x81c);
                match b2 {
                    0 => self.f_142bbc(a0 as u32, u32::MAX),
                    1 => self.f_142bbc((k / 16) as u32, 0),
                    2 => {
                        self.f_142bbc((k / 2) as u32, u32::MAX);
                        let k = self.ram.ri32(f + 0x81c);
                        self.f_145664((k / 2) as u32);
                    }
                    3 => {
                        self.f_142bbc((k / 16) as u32, u32::MAX);
                        let k = self.ram.ri32(f + 0x81c);
                        self.f_145664((k / 16) as u32);
                    }
                    4 => {
                        if self.ram.ri32(f + 0x12c) < 0 && self.a2_high(f) {
                            self.f_145634(3);
                            return Some(next);
                        }
                        self.f_142bbc(self.ram.r32(f + 0x81c), u32::MAX);
                        self.f_145664(self.ram.r32(f + 0x81c));
                        self.f_145634(0);
                    }
                    _ => {}
                }
                next
            }
            // the round's ending: the screen's fade (0x1f4228.. and messages 0x200 / 0x800), or the fighter's KO
            // camera (0x1317b8) with a time from the i16 values
            0x19 => {
                let kind = b2 as i8;
                let s0 = self.ram.ri16(ip + 4) as i32;
                let s1 = self.ram.ri16(ip + 6) as i32;
                let next = ip + 8;
                match kind {
                    0 => {
                        let base = 0x001f_4070u32;
                        self.ram.w32(base + 0x1b8, 5);
                        self.ram.wi32(base + 0x1bc, if s0 == 0 { -4 } else { 8 });
                        self.f_124d2c(0x200);
                        self.ram.w32(base + 0x1d0, 0);
                        self.ram.w32(base + 0x1ac, 0);
                        self.ram.w32(base + 0x1b0, if s0 == 0 { 0x3fc } else { 0 });
                        self.f_124d2c(0x800);
                        return Some(next);
                    }
                    1 => {}
                    2 => {
                        if self.f_131804(f) != 0 {
                            return Some(next);
                        }
                    }
                    _ => return Some(next),
                }
                let a1 = if s0 == 0 { 0 } else { s0.wrapping_abs().wrapping_add(0xff).wrapping_div(s0) };
                self.f_1317b8(f, a1 as u32, s1 as u32);
                next
            }
            _ => return None,
        })
    }
}

fn fx_follow_layout(ram: &Ram, object: u32, count: u32, size: u32) -> Option<(u32, u32)> {
    let field = |base: u32, offset: u32| (base != 0 && base <= ram.bytes.len() as u32 - offset - 4).then(|| ram.r32(base + offset));
    let set = field(object, 0x10)?;
    let model = field(set, 0x1c)?;
    let mut parts = field(model, 0x1c)?;
    if parts == 0 {
        parts = field(model, 0xc)?;
    }
    let aligned = |n: u32| Some(count.checked_mul(n)?.checked_add(15)? & !15);
    let buffers = parts.checked_mul(32)?.checked_mul(count)?;
    let bytes = aligned(0x18)?.checked_add(aligned(size)?)?.checked_add(buffers)?;
    (bytes > 0 && bytes <= ram.bytes.len() as u32).then_some((parts, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn following_effect_needs_a_live_object_and_bounded_buffers() {
        let mut ram = Ram::default();
        ram.w32(0x210, 0x400);
        ram.w32(0x41c, 0x600);
        ram.w32(0x60c, 3);
        assert_eq!(fx_follow_layout(&ram, 0x200, 1, 0x200), Some((3, 0x280)));
        assert_eq!(fx_follow_layout(&ram, 0x0200_0200, 1, 0x200), None);
        assert_eq!(fx_follow_layout(&ram, 0x200, u32::MAX, 0x200), None);
        ram.w32(0x61c, 0x0400_0400);
        assert_eq!(fx_follow_layout(&ram, 0x200, 1, 0x200), None);
    }
}
