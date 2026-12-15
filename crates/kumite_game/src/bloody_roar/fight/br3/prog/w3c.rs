//! The PS2 game's code ported by address (engine addition, `prog`): functions the third porting wave needed.
//!
//! The effect objects' command interpreters 0x19e258, 0x1a16b8, 0x1a17bc, 0x1a1f88 and 0x1a3358 (entries 11..15 of
//! the table at 0x1f7510 that the effect object task 0x190aa8 runs: each reads one command at the object's command
//! pointer +0xd0 and answers 0 to go on with the next command, nonzero to stop for this frame), and the helpers they
//! call: the effect object's creation (0x18fea0, 0x1901b8, 0x1902b0), a model's bone matrix by index (0x19068c) and
//! a matrix whose y axis is a given direction (0x1904bc).
//!
//! Functions here that hand the address of a stack buffer to another function keep that buffer in the game's RAM, on
//! the shared stack of `b13b` (`frame_enter` / `frame_leave`, the same word and top).
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return, clippy::too_many_arguments, clippy::manual_range_contains, clippy::if_same_then_else)]

use super::super::ram::Ram;
#[allow(unused_imports)]
use super::super::Machine;

/// The word holding the stack pointer of the stack buffers (the one `b13b` uses).
const STACK_PTR: u32 = 0x01ff_fff0;
/// The top of the stack buffers.
const STACK_TOP: u32 = 0x01ff_f000;

/// A stack frame of `n` bytes (16-byte aligned): its address.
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

/// VU0's division (VDIV): the largest float of the right sign for a division by zero.
fn vu_div(a: f32, b: f32) -> f32 {
    super::ps2_div(a, b)
}

/// x*x + y*y + z*z (VMUL.xyz, VADDy.x, VADDz.x).
fn vsq(v: [f32; 4]) -> f32 {
    let x = v[0] * v[0] + v[1] * v[1];
    x + v[2] * v[2]
}

/// The xyz length (VSQRT).
fn vlen(v: [f32; 4]) -> f32 {
    vsq(v).abs().sqrt()
}

/// The program's normalize macro: xyz scaled by 1 / length (VDIV), w 0.
fn vnorm(v: [f32; 4]) -> [f32; 4] {
    let q = vu_div(1.0, vlen(v));
    [v[0] * q, v[1] * q, v[2] * q, 0.0]
}

/// The program's outer product macro (VOPMULA / VOPMSUB, then w cleared): a x b.
fn vcross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[1] * b[2] - b[1] * a[2], a[2] * b[0] - b[2] * a[0], a[0] * b[1] - b[0] * a[1], 0.0]
}

fn vadd(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

fn vsub(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

fn vscale(a: [f32; 4], k: f32) -> [f32; 4] {
    [a[0] * k, a[1] * k, a[2] * k, a[3] * k]
}

/// a * t + b * (1 - t) (VMULAx / VMADDx with t and 1 - t, all four fields).
fn vlerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let u = 1.0 - t;
    [a[0] * t + b[0] * u, a[1] * t + b[1] * u, a[2] * t + b[2] * u, a[3] * t + b[3] * u]
}

/// A double from the program's constant data.
fn dconst(ram: &Ram, a: u32) -> f64 {
    f64::from_bits(ram.r64(a))
}

/// The effect object's command pointer (+0xd0).
const CMD: u32 = 0xd0;

impl Machine {
    /// The next command word of effect object `o` (+0xd0 advanced by 4).
    fn w3c_op(&mut self, o: u32) -> u32 {
        let p = self.ram.r32(o + CMD);
        let op = self.ram.r32(p);
        self.ram.w32(o + CMD, p.wrapping_add(4));
        op
    }

    /// An attachment record (0x40 bytes) taken from the effect object's record pool (+0xbc, advanced by 0x40) and
    /// stored at `slot`: flags 4 (0x404 when `f` is 0) | 0x800, parent `parent` (+4, when not 0), +8 / +0xc / +0x20
    /// .. +0x28 zero, +0x10 the zero vector, +0x2c `f`. `parent` is computed by the caller after the pool step
    /// (`parent_of` gets the slot's record).
    fn w3c_attach(&mut self, o: u32, slot: u32, parent_of: impl Fn(&Ram) -> u32, f: f32) {
        let rec = self.ram.r32(o + 0xbc);
        self.ram.w32(slot, rec);
        self.ram.w32(o + 0xbc, rec.wrapping_add(0x40));
        let n = self.ram.r32(slot);
        self.ram.w32(n + 8, 0);
        self.ram.w32(n + 4, 0);
        self.ram.w32(n + 0xc, 0);
        self.ram.wv4(n + 0x10, [0.0; 4]);
        let parent = parent_of(&self.ram);
        self.ram.w32(n, 4);
        if f == 0.0 {
            self.ram.w32(n, 0x404);
        }
        let v = self.ram.r32(n) | 0x800;
        self.ram.w32(n, v);
        if parent != 0 {
            self.ram.w32(n + 4, parent);
        }
        self.ram.w32(n + 0x20, 0);
        self.ram.w32(n + 0x24, 0);
        self.ram.w32(n + 0x28, 0);
        self.ram.wf32(n + 0x2c, f);
    }

    /// 0x18fea0: a model effect object created (task 0x190aa8, priority 0x19, kind 1): `a1` the model data, up to
    /// `a2` instances taken from it (0x17290c, each marked 0x100), `a0` the command list, `a3` bytes of work per
    /// instance; one block from the heap 0x1f4e78 holds the instances' 0x18-byte entries (+0xe0), their work, and per
    /// instance a model object (0xc0 bytes plus 0xb0 per part, 0x40 per bone, 0x20 per part). Returns the object, or
    /// 0 (no instance: a debug message; no task).
    pub(crate) fn f_18fea0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let (s2, s1) = (a0, a1);
        let n = a2 as i32;
        // The instances (a stack array in the program, only read here).
        let mut inst: Vec<u32> = Vec::new();
        let mut s4: i32 = 0;
        if n > 0 {
            loop {
                let v1 = self.f_17290c(s1, 0xffff_ffff);
                inst.push(v1);
                if v1 == 0 {
                    break;
                }
                let f = self.ram.r32(v1) | 0x100;
                self.ram.w32(v1, f);
                s4 += 1;
                if s4 >= n {
                    break;
                }
            }
        }
        if s4 == 0 {
            self.f_1ebbd8(0x0020_5bf8);
            return 0;
        }
        let s0 = s4 as u32;
        let s3 = self.f_1248ac(0x19, 0x0019_0aa8, 0x100);
        if s3 == 0 {
            return 0;
        }
        self.f_1ebac8(s3, 0, 0x100);
        self.ram.w32(s3, 1);
        self.ram.w32(s3 + 4, 0);
        self.ram.w32(s3 + 0xd8, s1);
        self.ram.w32(s3 + 0xdc, s0);
        self.ram.w32(s3 + 0xd0, s2);
        let l = s3 + 0xe8;
        self.ram.w32(s3 + 0xe8, 1);
        self.ram.w32(l + 4, l);
        self.ram.w32(l + 8, l);
        let m = self.ram.r32(self.ram.r32(s3 + 0xd8) + 0x1c);
        let mut s5 = self.ram.r32(m + 0x1c);
        if s5 == 0 {
            s5 = self.ram.r32(m + 0xc);
        }
        let m = self.ram.r32(self.ram.r32(s3 + 0xd8) + 0x1c);
        let s6 = s5.wrapping_add(self.ram.r32(m + 0x24));
        let cnt = self.ram.r32(s3 + 0xdc);
        let w = a3;
        let ents = (cnt.wrapping_mul(0x18).wrapping_add(0xf)) & 0xffff_fff0;
        let wk = (w.wrapping_mul(cnt).wrapping_add(0xf)) & 0xffff_fff0;
        let per = s5.wrapping_mul(0xb0).wrapping_add((s6 << 6).wrapping_add(0xc0)).wrapping_add(s5 << 5);
        let v0 = self.f_123544(0x001f_4e78, ents.wrapping_add(wk).wrapping_add(per.wrapping_mul(cnt)));
        self.ram.w32(s3 + 0xe0, v0);
        let v1 = self.ram.r32(s3 + 0xdc);
        let s0w = (v1.wrapping_mul(0x18).wrapping_add(0xf) & 0xffff_fff0).wrapping_add(v0);
        self.ram.w32(s3 + 0xbc, s0w);
        let mut s2 = (w.wrapping_mul(v1).wrapping_add(0xf) & 0xffff_fff0).wrapping_add(s0w);
        if v1 as i32 > 0 {
            let parts = s5.wrapping_mul(0xb0);
            let bones = s6 << 6;
            let s6b = s5 << 4;
            let mut i: u32 = 0;
            let mut s1 = s2;
            loop {
                let s0 = i.wrapping_mul(0x18);
                let e = self.ram.r32(s3 + 0xe0);
                self.ram.w32(s0.wrapping_add(e), 0);
                let e = self.ram.r32(s3 + 0xe0);
                self.ram.w32(s0.wrapping_add(e) + 4, inst[i as usize]);
                let e = self.ram.r32(s3 + 0xe0);
                self.ram.w32(s0.wrapping_add(e) + 8, s2);
                self.f_16e510(s2);
                self.f_16e6fc(s2);
                self.ram.w32(s2, 0);
                let e = self.ram.r32(s3 + 0xe0);
                let v = self.ram.r32(s0.wrapping_add(e) + 4);
                self.ram.w32(s2 + 0x10, v);
                let a0 = s2 + 0xc0;
                self.ram.w32(s2 + 0x14, a0);
                self.ram.w32(s2 + 0x1c, parts.wrapping_add(a0));
                self.ram.w32(s2 + 0x18, 0);
                self.ram.w32(s2 + 0xb0, 0);
                self.ram.w32(s2 + 0xb4, 0);
                self.f_1786b0(a0, s5);
                let e = self.ram.r32(s3 + 0xe0);
                let v = bones.wrapping_add(self.ram.r32(s2 + 0x1c));
                self.ram.w32(s0.wrapping_add(e) + 0x10, v);
                let e = self.ram.r32(s3 + 0xe0);
                let v = s6b.wrapping_add(self.ram.r32(s0.wrapping_add(e) + 0x10));
                self.ram.w32(s0.wrapping_add(e) + 0x14, v);
                let e = s0.wrapping_add(self.ram.r32(s3 + 0xe0));
                s2 = s6b.wrapping_add(self.ram.r32(e + 0x14));
                let (x, y) = (self.ram.r32(e + 4), self.ram.r32(s1 + 0x1c));
                self.f_105054(x, y);
                i += 1;
                s1 = s2;
                if i as i32 >= self.ram.r32(s3 + 0xdc) as i32 {
                    break;
                }
            }
        }
        s3
    }
}

impl Machine {
    /// 0x1901b8: a plain effect object created (task 0x190aa8, priority 0x19, kind 2): `a0` the command list, `a1`
    /// / `a2` kept at +0xd8 / +0xdc (`a2` entries), one zeroed heap block (0x1f4e78) of 0x80 bytes per entry (+0xe4)
    /// then `a3` bytes per entry of work (+0xbc). Returns the object or 0.
    pub(crate) fn f_1901b8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let s0 = self.f_1248ac(0x19, 0x0019_0aa8, 0x100);
        if s0 == 0 {
            return 0;
        }
        self.f_1ebac8(s0, 0, 0x100);
        self.ram.w32(s0, 2);
        self.ram.w32(s0 + 4, 0);
        self.ram.w32(s0 + 0xd8, a1);
        self.ram.w32(s0 + 0xdc, a2);
        self.ram.w32(s0 + 0xd0, a0);
        let l = s0 + 0xe8;
        self.ram.w32(s0 + 0xe8, 1);
        self.ram.w32(l + 4, l);
        self.ram.w32(l + 8, l);
        let n = self.ram.r32(s0 + 0xdc);
        let size = (n << 7).wrapping_add(a3.wrapping_mul(n).wrapping_add(0xf) & 0xffff_fff0);
        let v0 = self.f_123544(0x001f_4e78, size);
        self.ram.w32(s0 + 0xe4, v0);
        let a2 = self.ram.r32(s0 + 0xdc) << 7;
        self.ram.w32(s0 + 0xbc, a2.wrapping_add(v0));
        self.f_1ebac8(v0, 0, size);
        s0
    }

    /// 0x1902b0: the effect object of key `a3` in group `a2` (eight slots per group at 0x1f7550): the one there
    /// (*a0 = -1), or a new one (task 0x190aa8 under `a1` by 0x124830, kind 6, +8 the key, +0x58 / +0x5c the group and
    /// slot; *a0 = 1). 0 when the group is full or no task is free.
    pub(crate) fn f_1902b0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let group = 0x001f_7550u32.wrapping_add(a2 << 5);
        let mut found_free = false;
        let mut used = 0;
        let mut s3: u32 = 0;
        let mut i: u32 = 0;
        while (i as i32) < 8 {
            let s0 = self.ram.r32(group.wrapping_add(i << 2));
            if s0 != 0 {
                used += 1;
                if self.ram.r32(s0 + 8) == a3 {
                    self.ram.w32(a0, 0xffff_ffff);
                    return s0;
                }
            } else if !found_free {
                s3 = i;
                found_free = true;
            }
            i += 1;
        }
        if used == 8 {
            return 0;
        }
        let s0 = self.f_124830(a1, 0x0019_0aa8, 0x100);
        if s0 == 0 {
            return 0;
        }
        self.f_1ebac8(s0, 0, 0x100);
        self.ram.w32(s0, 6);
        self.ram.w32(s0 + 4, 0);
        let l = s0 + 0xe8;
        self.ram.w32(s0 + 0xe8, 1);
        self.ram.w32(l + 4, l);
        self.ram.w32(l + 8, l);
        self.ram.w32(group.wrapping_add(s3 << 2), s0);
        self.ram.w32(s0 + 8, a3);
        self.ram.w32(s0 + 0x58, a2);
        self.ram.w32(s0 + 0x5c, s3);
        self.ram.w32(a0, 1);
        s0
    }

    /// 0x1a16b8: effect command set 12 (the screen effect commands): 0 0x124d2c(arg), 1 0x124d98(arg, arg), 2 the
    /// two words at 0x1f421c / 0x1f4220, 3 a sub-list (+0xb4, relative to the command) with a count (+0xb0), 4 the
    /// sub-lists cleared, 5 the +0xb8 sub-list (relative). Always goes on (0).
    pub(crate) fn f_1a16b8(&mut self, a0: u32) -> u32 {
        let s0 = a0;
        let op = self.w3c_op(s0);
        match op {
            0 => {
                let p = self.ram.r32(s0 + CMD);
                self.f_124d2c(self.ram.r32(p));
                let p = self.ram.r32(s0 + CMD);
                self.ram.w32(s0 + CMD, p.wrapping_add(8));
            }
            1 => {
                let p = self.ram.r32(s0 + CMD);
                self.f_124d98(self.ram.r32(p), self.ram.r32(p + 4));
                let p = self.ram.r32(s0 + CMD);
                self.ram.w32(s0 + CMD, p.wrapping_add(8));
            }
            2 => {
                let v1 = 0x001f_4070;
                let p = self.ram.r32(s0 + CMD);
                let v = self.ram.r32(p);
                self.ram.w32(v1 + 0x1ac, v);
                let p = self.ram.r32(s0 + CMD);
                let v = self.ram.r32(p + 4);
                self.ram.w32(v1 + 0x1b0, v);
                let p = self.ram.r32(s0 + CMD);
                self.ram.w32(s0 + CMD, p.wrapping_add(8));
            }
            3 => {
                let p = self.ram.r32(s0 + CMD);
                let v = self.ram.r32(p).wrapping_add(p);
                self.ram.w32(s0 + 0xb4, v);
                let v = self.ram.r32(p + 4);
                self.ram.w32(s0 + 0xb0, v);
                self.ram.w32(s0 + CMD, p.wrapping_add(8));
            }
            4 => {
                let p = self.ram.r32(s0 + CMD);
                self.ram.w32(s0 + CMD, p.wrapping_add(8));
                self.ram.w32(s0 + 0xb4, 0);
                self.ram.w32(s0 + 0xb8, 0);
                self.ram.w32(s0 + 0xb0, 0);
            }
            5 => {
                let p = self.ram.r32(s0 + CMD);
                let v = self.ram.r32(p).wrapping_add(p);
                self.ram.w32(s0 + 0xb8, v);
                self.ram.w32(s0 + CMD, p.wrapping_add(8));
            }
            _ => {}
        }
        0
    }
}

impl Machine {
    /// 0x1a17bc: effect command set 13 (attachments and hit tests): 0 an attachment record (`w3c_attach`) for
    /// entry i (all entries when i < 0) of the per-entry 0x80-byte table (+0xe4: record at +0x2c, parent +0x30),
    /// 1 0x1264fc with a hit table entry of 0x1f5090, 2 0x12711c on entry i's record (all when i < 0), 3 like 0 on
    /// the model instances' 0x18-byte entries (+0xe0: record +0xc, parent the instance's model +0x70), 4 +0xa8 set
    /// when a bone of an object (the object slots +0x70) is nearer than a distance to entry i's model (+0xa0), 5 +0xa8
    /// set when a fighter's hit sphere touches the other's body (their midpoint and the fighter's centre averaged into
    /// position slot n, a direction from the fighters' angles into slot m). Always goes on (0).
    pub(crate) fn f_1a17bc(&mut self, a0: u32) -> u32 {
        let s2 = a0;
        let op = self.w3c_op(s2);
        match op {
            0 => {
                let p = self.ram.r32(s2 + CMD);
                let a1 = self.ram.r32(p);
                let f1 = self.ram.rf32(p + 4);
                self.ram.w32(s2 + CMD, p.wrapping_add(8));
                if (a1 as i32) >= 0 {
                    self.w3c_attach13(s2, a1, f1);
                } else {
                    if self.ram.r32(s2 + 0xdc) as i32 <= 0 {
                        return 0;
                    }
                    let mut i: u32 = 0;
                    loop {
                        self.w3c_attach13(s2, i, f1);
                        i += 1;
                        if (i as i32) >= self.ram.r32(s2 + 0xdc) as i32 {
                            break;
                        }
                    }
                }
                0
            }
            1 => {
                let p = self.ram.r32(s2 + CMD);
                let (a0, a1, a2, v1) = (self.ram.r32(p), self.ram.r32(p + 4), self.ram.r32(p + 8), self.ram.r32(p + 0xc));
                self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
                self.f_1264fc(a0, a1, a2, v1.wrapping_mul(0x18).wrapping_add(0x001f_5090));
                0
            }
            2 => {
                let p = self.ram.r32(s2 + CMD);
                let (s0, s1, s3, a3) = (self.ram.r32(p), self.ram.r32(p + 4), self.ram.r32(p + 8), self.ram.r32(p + 0xc));
                self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
                let hit = a3.wrapping_mul(0x18).wrapping_add(0x001f_5090);
                if (s0 as i32) >= 0 {
                    let e = self.ram.r32(s2 + 0xe4);
                    let a0 = self.ram.r32((s0 << 7).wrapping_add(e) + 0x2c);
                    if a0 != 0 {
                        self.f_12711c(a0, s1, s3, hit);
                    }
                } else {
                    if self.ram.r32(s2 + 0xdc) as i32 <= 0 {
                        return 0;
                    }
                    let mut i: u32 = 0;
                    loop {
                        let e = self.ram.r32(s2 + 0xe4);
                        let a0 = self.ram.r32((i << 7).wrapping_add(e) + 0x2c);
                        if a0 != 0 {
                            self.f_12711c(a0, s1, s3, hit);
                        }
                        i += 1;
                        if (i as i32) >= self.ram.r32(s2 + 0xdc) as i32 {
                            break;
                        }
                    }
                }
                0
            }
            3 => {
                let p = self.ram.r32(s2 + CMD);
                let a1 = self.ram.r32(p);
                let f1 = self.ram.rf32(p + 4);
                self.ram.w32(s2 + CMD, p.wrapping_add(8));
                if (a1 as i32) >= 0 {
                    self.w3c_attach13m(s2, a1, f1);
                } else {
                    if self.ram.r32(s2 + 0xdc) as i32 <= 0 {
                        return 0;
                    }
                    let mut i: u32 = 0;
                    loop {
                        self.w3c_attach13m(s2, i, f1);
                        i += 1;
                        if (i as i32) >= self.ram.r32(s2 + 0xdc) as i32 {
                            break;
                        }
                    }
                }
                0
            }
            4 => {
                let v1 = self.ram.r32(s2 + CMD);
                let mut s0 = self.ram.ri16(v1) as i32;
                let k = self.ram.ri16(v1 + 2) as i32 as u32;
                let a1 = self.ram.r32(s2.wrapping_add(k << 2).wrapping_add(0x70));
                let mut a2 = self.ram.ri16(v1 + 4) as i32 as u32;
                let k2 = self.ram.ri16(v1 + 6) as i32 as u32;
                let f20 = self.ram.rf32(v1 + 8);
                self.ram.w32(s2 + CMD, v1.wrapping_add(0x18));
                if (a2 as i32) < 0 {
                    a2 = self.ram.ri16(s2.wrapping_add(k2 << 2).wrapping_add(0x50)) as i32 as u32;
                }
                let (x, y) = (self.ram.r32(a1 + 0x114), self.ram.r32(a1 + 0x110));
                let bone = self.f_19068c(x, y, a2);
                let a0 = if s0 >= 0 {
                    s0 + 1
                } else {
                    let n = self.ram.r32(s2 + 0xdc) as i32;
                    s0 = 0;
                    n
                };
                if s0 < a0 {
                    let t0 = self.ram.r32(s2 + 0xe0);
                    let b = self.ram.rv4(bone.wrapping_add(0x30));
                    loop {
                        let e = (s0 as u32).wrapping_mul(0x18).wrapping_add(t0);
                        let m = self.ram.r32(e + 8);
                        let d = vsub(self.ram.rv4(m.wrapping_add(0xa0)), b);
                        let q = vlen(d);
                        if q < f20 {
                            self.ram.w32(s2 + 0xa8, 1);
                            return 0;
                        }
                        s0 = (s0 + 1) as i16 as i32;
                        if s0 >= a0 {
                            break;
                        }
                    }
                }
                self.ram.w32(s2 + 0xa8, 0);
                0
            }
            5 => {
                let v1 = self.ram.r32(s2 + CMD);
                let s5 = self.ram.ri16(v1) as i32 as u32;
                let s6 = self.ram.ri16(v1 + 2) as i32 as u32;
                let k = self.ram.ri16(v1 + 4) as i32 as u32;
                let s4 = self.ram.r32((s2 + 0x70).wrapping_add(k << 2));
                let k = self.ram.ri16(v1 + 6) as i32 as u32;
                let s3 = self.ram.r32((s2 + 0x70).wrapping_add(k << 2));
                self.ram.w32(s2 + CMD, v1.wrapping_add(8));
                self.ram.w32(s2 + 0xa8, 0);
                let f = self.ram.r32(s3 + 0x128);
                let any = if f & 0x40000 != 0 {
                    true
                } else if f & 0x30000 == 0 {
                    false
                } else if f & 0x0800_0000 != 0 {
                    false
                } else {
                    let d = self.ram.r64(s3 + 0x128) & 0x8000_0080_0000_0000;
                    d != 0x0000_0080_0000_0000
                };
                let v0 = self.ram.r32(s4 + 0x134);
                if any {
                    if v0 & 0x1000 == 0 {
                        return 0;
                    }
                }
                let mut a1 = self.ram.r32(s4 + 0x150);
                if self.ram.ri32(a1 + 0x34) <= 0 {
                    return 0;
                }
                let mut s1: i32 = 0;
                loop {
                    let s0 = ((s1 as u32) << 6).wrapping_add(self.ram.r32(a1 + 0x3c));
                    s1 += 1;
                    if self.ram.r32(s0) & 3 == 0 {
                        let x = self.ram.r32(s3 + 0x154);
                        if self.f_1272b0(x, a1, s0) != 0 {
                            self.w3c_touch(s2, s0, s3, s4, s5, s6);
                            return 0;
                        }
                    }
                    a1 = self.ram.r32(s4 + 0x150);
                    if s1 >= self.ram.ri32(a1 + 0x34) {
                        break;
                    }
                }
                0
            }
            _ => 0,
        }
    }

    /// 0x1a17bc command 0 for entry `i`: its attachment record (+0x2c of the 0x80-byte entry, parent the entry's
    /// +0x30).
    fn w3c_attach13(&mut self, s2: u32, i: u32, f1: f32) {
        let e = self.ram.r32(s2 + 0xe4);
        let slot = (i << 7).wrapping_add(e).wrapping_add(0x2c);
        self.w3c_attach(s2, slot, move |ram| (i << 7).wrapping_add(ram.r32(s2 + 0xe4)).wrapping_add(0x30), f1);
    }

    /// 0x1a17bc command 3 for instance `i`: its attachment record (+0xc of the 0x18-byte entry, parent the model's
    /// +0x70).
    fn w3c_attach13m(&mut self, s2: u32, i: u32, f1: f32) {
        let e = self.ram.r32(s2 + 0xe0);
        let slot = i.wrapping_mul(0x18).wrapping_add(e).wrapping_add(0xc);
        self.w3c_attach(
            s2,
            slot,
            move |ram| {
                let e = i.wrapping_mul(0x18).wrapping_add(ram.r32(s2 + 0xe0));
                ram.r32(e + 8).wrapping_add(0x70)
            },
            f1,
        );
    }

    /// 0x1a17bc command 5's hit (0x1a1e3c): position slot `s5` (+0x10 + 16 n) the average of the hit sphere's
    /// two points (`s0` +0x20 / +0x30) averaged with the fighter `s3`'s sphere centre (0x13a7ec), w 1; direction
    /// slot `s6` from the fighters' angles (0x121170); +0xa8 set.
    fn w3c_touch(&mut self, s2: u32, s0: u32, s3: u32, s4: u32, s5: u32, s6: u32) {
        let sp = frame_enter(&mut self.ram, 0x20);
        let mid = vlerp(self.ram.rv4(s0 + 0x20), self.ram.rv4(s0 + 0x30), 0.5);
        self.ram.wv4(sp, mid);
        let c = sp + 0x10;
        let x = self.ram.r32(s3 + 0x154);
        self.f_13a7ec(x, c);
        let v1 = s5 << 4;
        let r = vlerp(self.ram.rv4(sp), self.ram.rv4(c), 0.5);
        self.ram.wv4(v1.wrapping_add(s2).wrapping_add(0x10), r);
        self.ram.wf32(s2.wrapping_add(v1).wrapping_add(0x1c), 1.0);
        let a0 = s2.wrapping_add((s6 << 4).wrapping_add(0x10));
        let m = self.ram.r32(s4 + 0x24);
        let a1 = self.ram.r32(m + 0x1d4).wrapping_add(0x4000).wrapping_neg();
        let a2 = self.ram.r32(s4 + 0x284).wrapping_add(0x4000).wrapping_neg();
        self.f_121170(a0, a1, a2, 0.0);
        frame_leave(&mut self.ram, sp, 0x20);
        self.ram.w32(s2 + 0xa8, 1);
    }
}

/// The small-data float at gp - `off` (gp = 0x213ef0).
fn gpf(ram: &Ram, off: u32) -> f32 {
    ram.rf32(0x0021_3ef0 - off)
}

/// 2^-31 (0x30000000), the scale the effects put on rand().
const R31: f32 = 1.0 / 2_147_483_648.0;

/// rand() as the program's float scale gives it: r * k * 2^-31 + b (cvt.s.w, mul.s, mul.s, add.s).
fn rnd(r: u32, k: f32, b: f32) -> f32 {
    (r as i32 as f32) * k * R31 + b
}

/// rand() as the program's double scale gives it: (r * k * 2^-31 + b) as a float.
fn rnd_d(r: u32, k: f64, b: f64) -> f32 {
    ((r as i32 as f64) * k * (1.0 / 2_147_483_648.0) + b) as f32
}

/// The program's signed division by 32768 (x + 0x7fff when negative, then shifted).
fn div32k(x: i32) -> i32 {
    (if x < 0 { x.wrapping_add(0x7fff) } else { x }) >> 15
}

/// The matrix at `m` times the vector `v` (VMULAx / VMADDAy / VMADDAz / VMADDw: rows scaled by x, y, z, w).
fn mulv(ram: &Ram, m: u32, v: [f32; 4]) -> [f32; 4] {
    let (r0, r1, r2, r3) = (ram.rv4(m), ram.rv4(m.wrapping_add(0x10)), ram.rv4(m.wrapping_add(0x20)), ram.rv4(m.wrapping_add(0x30)));
    std::array::from_fn(|i| r0[i] * v[0] + r1[i] * v[1] + r2[i] * v[2] + r3[i] * v[3])
}

impl Machine {
    /// A record of `size` bytes taken from effect object `o`'s pool (+0xbc) and linked at the tail of the object's
    /// list (+0xe8: its node at the record's +4 holds the record, the next and the previous node).
    fn w3c_link(&mut self, o: u32, size: u32) -> u32 {
        let l = o + 0xe8;
        let rec = self.ram.r32(o + 0xbc);
        self.ram.w32(o + 0xbc, rec.wrapping_add(size));
        let node = rec.wrapping_add(4);
        let tail = self.ram.r32(l + 8);
        self.ram.w32(tail.wrapping_add(4), node);
        self.ram.w32(rec.wrapping_add(4), rec);
        self.ram.w32(node.wrapping_add(4), l);
        let tail = self.ram.r32(l + 8);
        self.ram.w32(node.wrapping_add(8), tail);
        self.ram.w32(l + 8, node);
        rec
    }

    /// Entry `i` of effect object `o`'s 0x80-byte table (+0xe4).
    fn w3c_ent(&self, o: u32, i: u32) -> u32 {
        (i << 7).wrapping_add(self.ram.r32(o + 0xe4))
    }

    /// A moving particle record (kind 2, 0x40 bytes, linked) of entry `i`: +0x34 the entry's life (+0x1c), +0x30
    /// the entry's position (+0x60). The caller sets its velocity (+0x10) and the velocity's step (+0x20).
    fn w3c_mover(&mut self, o: u32, i: u32) -> u32 {
        let s0 = self.w3c_link(o, 0x40);
        self.ram.w32(s0, 2);
        let e = self.w3c_ent(o, i);
        self.ram.w32(s0 + 0x34, self.ram.r32(e + 0x1c));
        let e = self.w3c_ent(o, i);
        self.ram.w32(s0 + 0x30, e.wrapping_add(0x60));
        s0
    }

    /// A fade record (kind 3, 0x30 bytes, linked) of entry `i`: +0x20 the life, +0x10 / +0x14 the steps from the
    /// entry's sizes (+0x20 / +0x24) to `to` over the life, +0x18 / +0x1c the sizes' addresses.
    fn w3c_fader(&mut self, o: u32, i: u32, to: f32) {
        let a0 = self.w3c_link(o, 0x30);
        self.ram.w32(a0, 3);
        let e = self.w3c_ent(o, i);
        self.ram.w32(a0 + 0x20, self.ram.r32(e + 0x1c));
        self.w3c_fader_rest(o, i, a0, to);
    }

    /// The fade record's steps and size addresses (after its life).
    fn w3c_fader_rest(&mut self, o: u32, i: u32, a0: u32, to: f32) {
        let e = self.w3c_ent(o, i);
        let n = self.ram.ri32(e + 0x1c) as f32;
        let v = super::ps2_div(to - self.ram.rf32(e + 0x20), n);
        self.ram.wf32(a0 + 0x10, v);
        let e = self.w3c_ent(o, i);
        let n = self.ram.ri32(e + 0x1c) as f32;
        let v = super::ps2_div(to - self.ram.rf32(e + 0x24), n);
        self.ram.wf32(a0 + 0x14, v);
        let e = self.w3c_ent(o, i);
        self.ram.w32(a0 + 0x18, e.wrapping_add(0x20));
        let e = self.w3c_ent(o, i);
        self.ram.w32(a0 + 0x1c, e.wrapping_add(0x24));
    }

    /// A colour fade record (kind 0, 0x30 bytes, linked) of every entry: +0x24 the life, +0x20 the entry's colour
    /// (+0x70), +0x10 `d` over the life (VDIV / VMULq).
    fn w3c_colour_fades(&mut self, o: u32, d: [f32; 4]) {
        if self.ram.ri32(o + 0xdc) <= 0 {
            return;
        }
        let mut i: u32 = 0;
        loop {
            let a0 = self.w3c_link(o, 0x30);
            self.ram.w32(a0, 0);
            let e = self.w3c_ent(o, i);
            self.ram.w32(a0 + 0x24, self.ram.r32(e + 0x1c));
            let e = self.w3c_ent(o, i);
            self.ram.w32(a0 + 0x20, e.wrapping_add(0x70));
            let e = self.w3c_ent(o, i);
            let n = self.ram.ri32(e + 0x1c) as f32;
            let q = vu_div(1.0, n);
            self.ram.wv4(a0 + 0x10, vscale(d, q));
            i += 1;
            if i as i32 >= self.ram.ri32(o + 0xdc) {
                break;
            }
        }
    }

    /// 0x1a1f88: effect command set 14 (particle bursts; one 8-byte command, the kind in its first word): 0 a burst
    /// along the object's direction (+0x20, or every way when it is zero) from its position (+0x10), 1 a ring of
    /// sparks around the direction, sized by 0x1f4bea, 2 a ring at a fighter's bone (+0xa4, bone +0x50, offset +0x60
    /// / +0x64). Each entry gets its life (+0x1c, the longest kept at +0xcc), sizes, position and colour; moving,
    /// fading and colour fade records are linked to the object's list. Always goes on (0).
    pub(crate) fn f_1a1f88(&mut self, a0: u32) -> u32 {
        let s4 = a0;
        let op = self.w3c_op(s4);
        match op {
            0 => {
                let sp = frame_enter(&mut self.ram, 0xb0);
                self.w3c_burst0(s4, sp);
                frame_leave(&mut self.ram, sp, 0xb0);
            }
            1 => {
                let sp = frame_enter(&mut self.ram, 0xb0);
                self.w3c_burst1(s4, sp);
                frame_leave(&mut self.ram, sp, 0xb0);
            }
            2 => {
                let sp = frame_enter(&mut self.ram, 0xb0);
                self.w3c_burst2(s4, sp);
                frame_leave(&mut self.ram, sp, 0xb0);
            }
            _ => {}
        }
        0
    }

    /// 0x1a1f88 command 0 (0x1a200c), `sp` the program's stack frame (0xb0 bytes).
    fn w3c_burst0(&mut self, s4: u32, sp: u32) {
        let p = self.ram.r32(s4 + CMD);
        self.ram.w32(s4 + CMD, p.wrapping_add(8));
        self.ram.wv4(sp, [210.0, 112.0, 140.0, 128.0]);
        let mut s6: i32 = 0;
        if self.ram.ri32(s4 + 0xdc) > 0 {
            let f20 = gpf(&self.ram, 0x7c80);
            let mut i: u32 = 0;
            loop {
                let e = self.w3c_ent(s4, i);
                self.ram.w32(e, 0);
                self.ram.w32(self.w3c_ent(s4, i) + 4, 0);
                self.ram.w32(self.w3c_ent(s4, i) + 8, 0x40);
                self.ram.w32(self.w3c_ent(s4, i) + 0xc, 0x20);
                self.ram.w32(self.w3c_ent(s4, i) + 0x10, 0x20);
                self.ram.w32(self.w3c_ent(s4, i) + 0x14, 0x20);
                let r = self.f_1ebc38();
                let a1 = self.w3c_ent(s4, i);
                let v1 = (self.ram.r32(s4 + 0x50) << 1).wrapping_add(0x10);
                let v1 = (v1 as i32).wrapping_mul((r & 0x7fff) as i32);
                self.ram.wi32(a1 + 0x1c, div32k(v1).wrapping_add(0xc));
                let e = self.w3c_ent(s4, i);
                let v1 = self.ram.ri32(e + 0x1c);
                if s6 < v1 {
                    s6 = v1;
                }
                self.ram.wf32(self.w3c_ent(s4, i) + 0x20, f20);
                self.ram.wf32(self.w3c_ent(s4, i) + 0x24, f20);
                let e = self.w3c_ent(s4, i);
                self.ram.copy(e + 0x60, s4 + 0x10, 16);
                self.ram.copy(e + 0x70, sp, 16);
                i += 1;
                if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                    break;
                }
            }
        }
        let len = vlen(self.ram.rv4(s4 + 0x20));
        if len == 0.0 {
            // Every way: random directions.
            if self.ram.ri32(s4 + 0xdc) > 0 {
                let s3 = sp + 0x10;
                let mut i: u32 = 0;
                loop {
                    let x = rnd(self.f_1ebc38(), 512.0, -256.0);
                    self.ram.wf32(sp + 0x10, x);
                    let y = rnd(self.f_1ebc38(), 512.0, -256.0);
                    self.ram.wf32(sp + 0x14, y);
                    let z = rnd(self.f_1ebc38(), 512.0, -256.0);
                    self.ram.wf32(sp + 0x18, z);
                    self.ram.wf32(sp + 0x1c, 1.0);
                    let v = vnorm(self.ram.rv4(s3));
                    self.ram.wv4(s3, v);
                    let s0 = self.w3c_mover(s4, i);
                    let r = self.f_1ebc38();
                    let f = rnd_d(r, dconst(&self.ram, 0x0020_61c8), dconst(&self.ram, 0x0020_61d0));
                    self.ram.wv4(sp, [f, f, f, 1.0]);
                    let vel = self.ram.rv4(sp);
                    let d = self.ram.rv4(s3);
                    self.ram.wv4(s0 + 0x10, [vel[0] * d[0], vel[1] * d[1], vel[2] * d[2], vel[3] * d[3]]);
                    let e = self.w3c_ent(s4, i);
                    let g = (-(self.ram.ri32(e + 0x1c) as f32) as f64 * dconst(&self.ram, 0x0020_61d8)) as f32;
                    let q = vu_div(1.0, g);
                    let v = vscale(self.ram.rv4(s0 + 0x10), q);
                    self.ram.wv4(s0 + 0x20, v);
                    i += 1;
                    if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                        break;
                    }
                }
            }
        } else {
            self.f_1904bc(s4 + 0x20, sp + 0x20);
            if self.ram.ri32(s4 + 0xdc) > 0 {
                let s2 = sp + 0x10;
                let s5 = sp + 0x20;
                let mut i: u32 = 0;
                loop {
                    let x = rnd(self.f_1ebc38(), 180.0, -90.0);
                    self.ram.wf32(sp + 0x10, x);
                    let y = rnd(self.f_1ebc38(), 360.0, -180.0);
                    self.ram.wf32(sp + 0x14, y);
                    self.ram.w32(sp + 0x18, 0);
                    self.ram.wf32(sp + 0x1c, 1.0);
                    self.f_121b64(s2, s2);
                    let v = mulv(&self.ram, s5, self.ram.rv4(s2));
                    self.ram.wv4(s2, v);
                    let s0 = self.w3c_mover(s4, i);
                    let r = self.f_1ebc38();
                    let f = rnd_d(r, dconst(&self.ram, 0x0020_61b0), dconst(&self.ram, 0x0020_61b8));
                    self.ram.wv4(sp, [f, f, f, 1.0]);
                    let vel = self.ram.rv4(sp);
                    let d = self.ram.rv4(s2);
                    self.ram.wv4(s0 + 0x10, [vel[0] * d[0], vel[1] * d[1], vel[2] * d[2], vel[3] * d[3]]);
                    let e = self.w3c_ent(s4, i);
                    let g = (-(self.ram.ri32(e + 0x1c) as f32) as f64 * dconst(&self.ram, 0x0020_61c0)) as f32;
                    let q = vu_div(1.0, g);
                    let v = vscale(self.ram.rv4(s0 + 0x10), q);
                    self.ram.wv4(s0 + 0x20, v);
                    i += 1;
                    if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                        break;
                    }
                }
            }
        }
        // The sizes fade to 2.4 (gp - 0x7c7c).
        if self.ram.ri32(s4 + 0xdc) > 0 {
            let f2 = gpf(&self.ram, 0x7c7c);
            let mut i: u32 = 0;
            loop {
                self.w3c_fader(s4, i, f2);
                i += 1;
                if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                    break;
                }
            }
        }
        // The colour fades from entry 0's colour to (210, 112, 140, 0).
        let d = vsub([210.0, 112.0, 140.0, 0.0], self.ram.rv4(self.ram.r32(s4 + 0xe4).wrapping_add(0x70)));
        self.ram.wv4(sp, d);
        self.w3c_colour_fades(s4, d);
        self.ram.wi32(s4 + 0xcc, s6);
    }

    /// The common start of 0x1a1f88 commands 1 and 2 for entry `i`: flags 0x80, sizes 0x40, +0x18 a random angle
    /// (0..0xffed).
    fn w3c_ring_entry(&mut self, s4: u32, i: u32) {
        let e = self.w3c_ent(s4, i);
        self.ram.w32(e, 0x80);
        self.ram.w32(self.w3c_ent(s4, i) + 4, 0);
        self.ram.w32(self.w3c_ent(s4, i) + 8, 0);
        self.ram.w32(self.w3c_ent(s4, i) + 0xc, 0);
        self.ram.w32(self.w3c_ent(s4, i) + 0x10, 0x40);
        self.ram.w32(self.w3c_ent(s4, i) + 0x14, 0x40);
        let r = self.f_1ebc38();
        let a1 = self.w3c_ent(s4, i);
        let v = ((r & 0x7fff) as i32).wrapping_mul(0xffed);
        self.ram.wi32(a1 + 0x18, div32k(v));
    }

    /// 0x1a1f88 command 1 (0x1a27bc).
    fn w3c_burst1(&mut self, s4: u32, sp: u32) {
        let mut s6: i32 = 0;
        let p = self.ram.r32(s4 + CMD);
        self.ram.w32(s4 + CMD, p.wrapping_add(8));
        if self.ram.ri32(s4 + 0xdc) > 0 {
            let mut i: u32 = 0;
            loop {
                self.w3c_ring_entry(s4, i);
                let s3 = self.f_1ebc38();
                let s2 = self.w3c_ent(s4, i);
                let n = self.ram.ri32(s4 + 0xdc) as f32 as f64;
                let s0 = n / 12.0 + 32.0 - 16.0;
                let d = s0 * ((s3 & 0x7fff) as f64) * (1.0 / 32768.0) + 16.0;
                self.ram.wi32(s2 + 0x1c, d as i32);
                let r = self.f_1ebc38();
                let s0 = self.w3c_ent(s4, i);
                let f = rnd_d(r, dconst(&self.ram, 0x0020_61e0), dconst(&self.ram, 0x0020_61e8));
                self.ram.wf32(s0 + 0x24, f);
                self.ram.wf32(s0 + 0x20, f);
                let a0 = self.ram.r32(s4 + 0xe4);
                self.ram.copy((i << 7).wrapping_add(a0) + 0x60, s4 + 0x10, 16);
                let v1 = self.ram.ri32((i << 7).wrapping_add(a0) + 0x1c);
                if s6 < v1 {
                    s6 = v1;
                }
                i += 1;
                if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                    break;
                }
            }
        }
        self.ram.wi32(s4 + 0xcc, s6);
        self.f_1904bc(s4 + 0x20, sp + 0x60);
        if self.ram.ri32(s4 + 0xdc) > 0 {
            let s6 = sp + 0xa0;
            let fp = sp + 0x60;
            let mut i: u32 = 0;
            loop {
                let x = rnd(self.f_1ebc38(), 24.0, -12.0);
                self.ram.wf32(sp + 0xa0, x);
                let y = rnd(self.f_1ebc38(), 360.0, -180.0);
                self.ram.wf32(sp + 0xa4, y);
                self.ram.w32(sp + 0xa8, 0);
                self.ram.wf32(sp + 0xac, 1.0);
                self.f_121b64(s6, s6);
                let v = mulv(&self.ram, fp, self.ram.rv4(s6));
                self.ram.wv4(s6, v);
                let s1 = self.w3c_mover(s4, i);
                let s3 = self.f_1ebc38();
                let h = self.ram.ri16(0x001f_4bb0 + 0x3a) as i32 as f32 as f64;
                let d = h * dconst(&self.ram, 0x0020_61f0) * (1.0 / 128.0) + dconst(&self.ram, 0x0020_61f8);
                let s0 = d * dconst(&self.ram, 0x0020_6200) - dconst(&self.ram, 0x0020_6208);
                let f0 = (s0 * (s3 as i32 as f64) * (1.0 / 2_147_483_648.0) + dconst(&self.ram, 0x0020_6210)) as f32;
                let a = self.ram.rv4(s6);
                self.ram.wv4(s1 + 0x10, [a[0] * f0, a[1] * f0, a[2] * f0, a[3]]);
                let e = self.w3c_ent(s4, i);
                let g = -(self.ram.ri32(e + 0x1c) as f32);
                let g = g + g;
                let q = vu_div(1.0, g);
                let v = vscale(self.ram.rv4(s1 + 0x10), q);
                self.ram.wv4(s1 + 0x20, v);
                let f = self.ram.rf32(s1 + 0x24) + gpf(&self.ram, 0x7c78);
                self.ram.wf32(s1 + 0x24, f);
                i += 1;
                if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                    break;
                }
            }
        }
        self.w3c_ring_tail(s4, sp, 40.0);
    }

    /// The end of 0x1a1f88 command 1 (0x1a2c48): the sizes fade to rand * `k` * 2^-31 + 12, then the colour
    /// fades (`w3c_colour_tail`).
    fn w3c_ring_tail(&mut self, s4: u32, sp: u32, k: f32) {
        if self.ram.ri32(s4 + 0xdc) > 0 {
            let mut i: u32 = 0;
            loop {
                let s1 = self.w3c_link(s4, 0x30);
                self.ram.w32(s1, 3);
                let e = self.w3c_ent(s4, i);
                self.ram.w32(s1 + 0x20, self.ram.r32(e + 0x1c));
                let f2 = rnd(self.f_1ebc38(), k, 12.0);
                self.w3c_fader_rest(s4, i, s1, f2);
                i += 1;
                if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                    break;
                }
            }
        }
        self.w3c_colour_tail(s4, sp + 0xa0);
    }

    /// The colour fades of 0x1a1f88 commands 1 and 2 (0x1a2d4c / 0x1a323c): by entry 0's colour (+0x70) with w
    /// cleared, minus that colour (xyz 0, w minus its w), kept at `buf`.
    fn w3c_colour_tail(&mut self, s4: u32, buf: u32) {
        let v1 = self.ram.r32(s4 + 0xe4).wrapping_add(0x70);
        self.ram.copy(buf, v1, 16);
        self.ram.w32(buf + 0xc, 0);
        let d = vsub(self.ram.rv4(buf), self.ram.rv4(v1));
        self.ram.wv4(buf, d);
        self.w3c_colour_fades(s4, d);
    }

    /// 0x1a1f88 command 2 (0x1a2e2c).
    fn w3c_burst2(&mut self, s4: u32, sp: u32) {
        let mut s1: i32 = 0;
        let p = self.ram.r32(s4 + CMD);
        self.ram.w32(s4 + CMD, p.wrapping_add(8));
        if self.ram.ri32(s4 + 0xdc) > 0 {
            let f20 = 12.0f32;
            let f21 = gpf(&self.ram, 0x7c74);
            let mut i: u32 = 0;
            loop {
                self.w3c_ring_entry(s4, i);
                let r = self.f_1ebc38();
                let v1 = self.w3c_ent(s4, i);
                let f0 = self.ram.ri32(s4 + 0xdc) as f32 / f20 + 38.0 - f20;
                let f0 = f0 * ((r & 0x7fff) as i32 as f32) * (1.0 / 32768.0) + f20;
                self.ram.wi32(v1 + 0x1c, f0 as i32);
                let r = self.f_1ebc38();
                let v1 = self.w3c_ent(s4, i);
                let f = rnd(r, f21, f21);
                self.ram.wf32(v1 + 0x24, f);
                self.ram.wf32(v1 + 0x20, f);
                let e = self.w3c_ent(s4, i);
                let v = self.ram.ri32(e + 0x1c);
                if s1 < v {
                    s1 = v;
                }
                i += 1;
                if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                    break;
                }
            }
        }
        self.ram.wi32(s4 + 0xcc, s1);
        let v0 = self.ram.r32(s4 + 0xa4);
        let (x, y, z) = (self.ram.r32(v0 + 0x114), self.ram.r32(v0 + 0x110), self.ram.r32(s4 + 0x50));
        let bone = self.f_19068c(x, y, z);
        let off = [self.ram.rf32(s4 + 0x60), self.ram.rf32(s4 + 0x64), 0.0, 1.0];
        self.ram.wv4(sp + 0xa0, off);
        let s0 = sp + 0xa0;
        self.f_121b64(s0, s0);
        let v = mulv(&self.ram, bone, self.ram.rv4(s0));
        self.ram.wv4(s0, v);
        self.f_1904bc(sp + 0xa0, sp + 0x60);
        if self.ram.ri32(s4 + 0xdc) > 0 {
            let s3 = sp + 0xa0;
            let s6 = sp + 0x60;
            let f21 = gpf(&self.ram, 0x7c70);
            let mut i: u32 = 0;
            loop {
                let x = rnd(self.f_1ebc38(), 16.0, -8.0);
                self.ram.wf32(sp + 0xa0, x);
                let y = rnd(self.f_1ebc38(), 360.0, -180.0);
                self.ram.wf32(sp + 0xa4, y);
                self.ram.w32(sp + 0xa8, 0);
                self.ram.wf32(sp + 0xac, 1.0);
                self.f_121b64(s3, s3);
                let v = mulv(&self.ram, s6, self.ram.rv4(s3));
                self.ram.wv4(s3, v);
                let s0 = self.w3c_link(s4, 0x40);
                let e = self.w3c_ent(s4, i);
                self.ram.w32(e + 0x28, s0.wrapping_add(4));
                self.ram.w32(s0, 2);
                let e = self.w3c_ent(s4, i);
                self.ram.w32(s0 + 0x34, self.ram.r32(e + 0x1c));
                let e = self.w3c_ent(s4, i);
                self.ram.w32(s0 + 0x30, e.wrapping_add(0x60));
                let r = self.f_1ebc38();
                let h = self.ram.ri16(0x001f_4bb0 + 0x3a) as i32 as f32;
                let f0 = h * gpf(&self.ram, 0x7c6c) * (1.0 / 128.0) + gpf(&self.ram, 0x7c68);
                let f0 = f0 * gpf(&self.ram, 0x7c64) - f21;
                let f0 = f0 * (r as i32 as f32) * R31 + f21;
                let a = self.ram.rv4(s3);
                self.ram.wv4(s0 + 0x10, [a[0] * f0, a[1] * f0, a[2] * f0, a[3]]);
                let e = self.w3c_ent(s4, i);
                let g = -(self.ram.ri32(e + 0x1c) as f32);
                let g = g + g;
                let q = vu_div(1.0, g);
                let v = vscale(self.ram.rv4(s0 + 0x10), q);
                self.ram.wv4(s0 + 0x20, v);
                let f = self.ram.rf32(s0 + 0x24) + gpf(&self.ram, 0x7c60);
                self.ram.wf32(s0 + 0x24, f);
                i += 1;
                if i as i32 >= self.ram.ri32(s4 + 0xdc) {
                    break;
                }
            }
        }
        // No size fades in this command: straight to the colour fades.
        self.w3c_colour_tail(s4, sp + 0xa0);
    }
}

/// The projection's matrix (view x projection) the effects' sprites go through.
const VIEW_PROJECTION: u32 = 0x001f_4590;

/// The 4x4 transpose (PEXTLW / PEXTUW / PCPYLD / PCPYUD) of the rows `m`.
fn transpose(m: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    std::array::from_fn(|r| std::array::from_fn(|c| m[c][r]))
}

/// Three rows times a vector (VMULAx / VMADDAy / VMADDz): r0 * v.x + r1 * v.y + r2 * v.z, all four fields.
fn mul3(r0: [f32; 4], r1: [f32; 4], r2: [f32; 4], v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| r0[i] * v[0] + r1[i] * v[1] + r2[i] * v[2])
}

/// Four rows times a vector (VMULAx / VMADDAy / VMADDAz / VMADDw).
fn mul4(m: [[f32; 4]; 4], v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| m[0][i] * v[0] + m[1][i] * v[1] + m[2][i] * v[2] + m[3][i] * v[3])
}

/// Component-wise product (VMUL.xyzw).
fn vmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
}

/// The stack frame 0x1a3358 runs on (its offsets are the program's).
const FRAME15: u32 = 0x240;

impl Machine {
    /// 0x1a3358: effect command set 15 (the effect objects' own commands, 30 kinds: the stop / wait, the head turn
    /// toward the camera, sprites, the hit sparks, the object's sub-effects and their positions). Answers 0 to go on,
    /// nonzero to stop for this frame (and 1 when the object ended).
    pub(crate) fn f_1a3358(&mut self, a0: u32) -> u32 {
        let s2 = a0;
        let op = self.w3c_op(s2);
        if op >= 0x1e {
            return 0;
        }
        let sp = frame_enter(&mut self.ram, FRAME15);
        let r = match op {
            0 => self.w3c_c15_end(s2),
            1 | 2 => self.w3c_c15_look(s2, sp),
            3 => self.w3c_c15_offset(s2, sp),
            4..=9 => self.w3c_c15_sprite(s2, sp),
            _ => self.w3c_c15_rest(s2, sp, op),
        };
        frame_leave(&mut self.ram, sp, FRAME15);
        r
    }

    /// 0x1a3358 command 0 (0x1a33c8): the end, unless the task before the object (-0x10, its key +8) is still the
    /// object's owner's and the owner's flag 0x100 is set (then the command is skipped and the list goes on).
    fn w3c_c15_end(&mut self, s2: u32) -> u32 {
        let a0 = s2.wrapping_sub(0x10);
        let v0 = self.ram.r32(a0);
        if self.ram.r32(a0 + 8) == self.ram.r32(v0.wrapping_add(8)) {
            let v0 = self.ram.r32(self.ram.r32(a0).wrapping_add(0x10));
            if v0 & 0x100 != 0 {
                let p = self.ram.r32(s2 + CMD);
                self.ram.w32(s2 + CMD, p.wrapping_add(8));
                return 0;
            }
        }
        self.ram.w32(s2 + 4, 0xf0);
        self.ram.w32(s2 + 0xd4, 0);
        self.ram.w32(s2 + 0xc4, 0);
        1
    }

    /// 0x1a3358 commands 1 / 2 (0x1a340c): the model instance's head (bone 5) turned toward the object's target
    /// direction (+0x30, blended by gp - 0x7c5c with the part 0x6f's direction in the head's frame), the angles
    /// clamped (30 / 40 / 90 degrees by the side angle), into part 0x6f's rotation (+0x70). The program's stack row
    /// at sp + 0x50 (the transpose's 4th row) is never written: its w column takes whatever the frame holds.
    fn w3c_c15_look(&mut self, s2: u32, sp: u32) -> u32 {
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let s0 = self.f_16e40c(m, 5);
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let s1 = self.f_16e40c(m, 0x6f);
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        let a1 = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let b = (s0 << 6).wrapping_add(self.ram.r32(a1 + 0x1c));
        self.ram.copy(sp + 0x20, b, 16);
        self.ram.copy(sp + 0x30, b.wrapping_add(0x20), 16);
        self.ram.copy(sp + 0x40, b.wrapping_add(0x10), 16);
        let rows: [[f32; 4]; 4] = std::array::from_fn(|r| self.ram.rv4(sp + 0x20 + 0x10 * r as u32));
        let t = transpose(rows);
        for (r, row) in t.iter().enumerate() {
            self.ram.wv4(sp + 0x60 + 0x10 * r as u32, *row);
        }
        let part = s1.wrapping_mul(0xb0).wrapping_add(self.ram.r32(a1 + 0x14)).wrapping_add(0x70);
        let v = mul3(rows[0], rows[1], rows[2], self.ram.rv4(part));
        let v = vnorm(v);
        self.ram.wv4(sp, v);
        let k = gpf(&self.ram, 0x7c5c);
        let a = self.ram.rv4(s2 + 0x30);
        let u = 1.0 - k;
        let l = [a[0] * k + v[0] * u, a[1] * k + v[1] * u, a[2] * k + v[2] * u, a[3]];
        let v = vnorm(l);
        let v = mul3(t[0], t[1], t[2], v);
        self.ram.wv4(sp, v);
        self.f_121ac4(sp + 0x10, sp);
        let f1 = self.ram.rf32(sp + 0x14);
        let ay = if f1 < 0.0 { -f1 } else { f1 };
        let f0 = self.ram.rf32(sp + 0x10);
        let lim = if ay < 70.0 && 30.0 < f0 {
            Some(30.0)
        } else if ay < 106.0 && 40.0 < f0 {
            Some(40.0)
        } else if 90.0 < f0 {
            Some(90.0)
        } else {
            None
        };
        if let Some(l) = lim {
            self.ram.wf32(sp + 0x10, l);
            self.f_121b64(sp, sp + 0x10);
        }
        let v1 = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let dst = s1.wrapping_mul(0xb0).wrapping_add(self.ram.r32(v1 + 0x14)).wrapping_add(0x70);
        self.ram.copy(dst, sp, 16);
        0
    }

    /// 0x1a3358 command 3 (0x1a371c): the object's position (+0x10) the point (52, -8, -4) scaled by the object
    /// slot 0's row 1, through its rows 0..2, plus its row 3.
    fn w3c_c15_offset(&mut self, s2: u32, sp: u32) -> u32 {
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        self.ram.wv4(sp + 0xa0, [52.0, -8.0, -4.0, 1.0]);
        let m = self.ram.r32(s2 + 0x70);
        let v = vmul(self.ram.rv4(m.wrapping_add(0x10)), self.ram.rv4(sp + 0xa0));
        self.ram.wv4(sp + 0xa0, v);
        let m = self.ram.r32(s2 + 0x70);
        let v = mul3(self.ram.rv4(m), self.ram.rv4(m.wrapping_add(0x10)), self.ram.rv4(m.wrapping_add(0x20)), v);
        self.ram.wv4(sp + 0xa0, v);
        let m = self.ram.r32(s2 + 0x70);
        let v = vadd(v, self.ram.rv4(m.wrapping_add(0x30)));
        self.ram.wv4(s2 + 0x10, v);
        0
    }

    /// 0x1a3358 commands 4..9 (0x1a37d4): a textured, blended sprite (PRIM 0x154: a strip, texture on, UV in texels)
    /// facing the object's direction (+0x20): entry 0's sizes (+0x20 / +0x24) halved make the four corners, turned
    /// by the basis of the direction, placed at entry 0's position (+0x60), projected (0x17ac78 with 0x1f4590; a
    /// clipped corner stops the command with its clip flags); the texture the object's model (+0xd8) names at +0x2c
    /// (TEX0 from its record, TCC on), colour entry 0's +0x70 (VFTOI0), UVs (0, 64) (0, 128) (64, 64) (64, 128). The
    /// engine draws it as one `Draw2d`; the GIF packet's bookkeeping (0x1f4328 / 0x1f4444) is left out (GFX.md).
    fn w3c_c15_sprite(&mut self, s2: u32, sp: u32) -> u32 {
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        let e = self.ram.r32(s2 + 0xe4);
        let hx = self.ram.rf32(e + 0x20) * 0.5;
        let hy = self.ram.rf32(e + 0x24) * 0.5;
        self.ram.wv4(sp + 0x100, [hx, 0.0, hy, 0.0]);
        self.ram.wv4(sp + 0x110, [hx, 0.0, -hy, 0.0]);
        self.ram.wv4(sp + 0x120, [-hx, 0.0, hy, 0.0]);
        self.ram.wv4(sp + 0x130, [-hx, 0.0, -hy, 0.0]);
        // The basis: row 0 the identity's x (y also set when the direction is not near vertical), crossed.
        let mut r0 = [1.0, 0.0, 0.0, 0.0];
        let dir = vnorm(self.ram.rv4(s2 + 0x20));
        let mut y = dir[1] as f64;
        if y < 0.0 {
            y = 0.0 - y;
        }
        if y > dconst(&self.ram, 0x0020_62d8) {
            r0[0] = 1.0;
        } else {
            r0[1] = 1.0;
        }
        let r0 = vnorm(vcross(r0, dir));
        let r2 = vnorm(vcross(r0, dir));
        let m = [r0, dir, r2, [0.0, 0.0, 0.0, 1.0]];
        for (k, row) in m.iter().enumerate() {
            self.ram.wv4(sp + 0x140 + 0x10 * k as u32, *row);
        }
        for k in 0..4u32 {
            let v = mul4(m, self.ram.rv4(sp + 0x100 + 0x10 * k));
            self.ram.wv4(sp + 0x100 + 0x10 * k, v);
        }
        for k in 0..4u32 {
            let e = self.ram.r32(s2 + 0xe4);
            let v = vadd(self.ram.rv4(sp + 0x100 + 0x10 * k), self.ram.rv4(e + 0x60));
            self.ram.wv4(sp + 0x100 + 0x10 * k, v);
        }
        for k in 0..4u32 {
            let v0 = self.f_17ac78(sp + 0xc0 + 0x10 * k, VIEW_PROJECTION, sp + 0x100 + 0x10 * k, 0, 0, 0, 0, 0.0, 0.0);
            if v0 != 0 {
                return v0;
            }
        }
        let tex = self.ram.r32(self.ram.r32(s2 + 0xd8) + 0x2c);
        let c = self.ram.rv4(self.ram.r32(s2 + 0xe4) + 0x70);
        let ci: [i32; 4] = c.map(|x| x as i32);
        let rgba = (ci[1] << 8 | ci[0] | ci[2] << 16 | ci[3] << 24) as u32;
        let tex0 = self.w3c_tex0(tex);
        let uvs: [u64; 4] = [0x0400_0000, 0x0800_0000, 0x0400_0400, 0x0800_0400];
        let xyz: [u64; 4] = std::array::from_fn(|k| {
            let o = sp + 0xc0 + 0x10 * k as u32;
            let x = self.ram.ri32(o) as i64 as u64;
            let y = (self.ram.ri32(o + 4) as i64 as u64) << 16;
            let z = ((self.ram.ri32(o + 8) >> 4) as i64 as u64) << 32;
            let w = ((self.ram.ri32(o + 0xc) >> 4) as i64 as u64) << 56;
            x | y | z | w
        });
        self.gs_regs[0x00] = 0x154;
        self.gs_regs[0x06] = tex0;
        self.gs_regs[0x01] = rgba as i32 as i64 as u64;
        self.gs_regs[0x03] = uvs[3];
        self.gs_regs[0x05] = xyz[3];
        let xy = |v: u64| [(v & 0xffff) as f32 / 16.0, ((v >> 16) & 0xffff) as f32 / 16.0];
        let uv = |v: u64| [(v & 0x3fff) as f32 / 16.0, ((v >> 16) & 0x3fff) as f32 / 16.0];
        self.draws.push(super::super::draw::Draw2d {
            shade: None,
            xy: [xy(xyz[0]), xy(xyz[1]), xy(xyz[2]), xy(xyz[3])],
            uv: [uv(uvs[0]), uv(uvs[1]), uv(uvs[2]), uv(uvs[3])],
            tex: self.tex_ref(tex),
            rgba: rgba.to_le_bytes(),
            tex_alpha: true,
            z: xyz.iter().map(|&v| (v >> 32) as u32).max().unwrap_or(0),
            prim: 0x154,
            alpha: self.gs_alpha,
            halved: true,
        });
        0
    }

    /// The TEX0 register the effects' sprites build from a texture record `a0`: TBP0 +0x1c, TBW +0x20, PSM +0x1e,
    /// TW +0x22, TH +0x23, TCC on, CBP (+0 -> +6), CPSM.. (+0 -> +8, bits 51..), CLD 1.
    fn w3c_tex0(&self, a0: u32) -> u64 {
        let mut v = self.ram.r16(a0 + 0x1c) as u64;
        v |= (self.ram.r16(a0 + 0x20) as u64) << 14;
        v |= (self.ram.r16(a0 + 0x1e) as u64) << 20;
        v |= (self.ram.r8(a0 + 0x22) as u64) << 26;
        v |= (self.ram.r8(a0 + 0x23) as u64) << 30;
        let a1 = self.ram.r32(a0);
        v |= ((self.ram.r16(a1 + 6) as u64) << 37) | (1 << 34);
        v |= (self.ram.r16(a1 + 8) as u64) << 51;
        v | (1 << 61)
    }
}

/// The collision query's result record (`f_12711c` / `f_126900`).
const HIT_QUERY: u32 = 0x001f_50a8;
/// The hit scratch block (0x1f4070): +0x1cc the found contact.
const HIT_VEC: u32 = 0x001f_4070;
/// The thrown object's bounce counter (gp - 0x5f2c).
const BOUNCES: u32 = 0x0020_dfc4;
/// The stage object's pointer (its +0x2c record: +0x80 the floor height).
const STAGE: u32 = 0x001f_54f4;

impl Machine {
    /// The floor height (the stage object 0x1f54f4's record +0x2c, +0x80).
    fn w3c_floor(&self) -> f32 {
        let s = self.ram.r32(self.ram.r32(STAGE) + 0x2c);
        self.ram.rf32(s + 0x80)
    }

    /// 0x1a3358 command 10 (0x1a3e64): each entry's attachment record (+0x2c) tested against the hit query 2
    /// (0x12711c); on a hit, a spark effect (group 0x19 key 1, 0x1902b0, then a plain effect object 0x1901b8 of the
    /// object's +0x90 list, placed at the contact pushed out from the entry's position, under the group's object);
    /// the entry's record node unlinked when the command's word is set; the entry's record and life cleared.
    fn w3c_c15_hits(&mut self, s2: u32, sp: u32) -> u32 {
        let p = self.ram.r32(s2 + CMD);
        let s7 = self.ram.r32(p);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        if self.ram.ri32(s2 + 0xdc) <= 0 {
            return 0;
        }
        let s5 = sp + 0x190;
        let s4 = sp + 0x1a0;
        let f20 = gpf(&self.ram, 0x7c58);
        let mut s3: u32 = 0;
        loop {
            let a0 = self.ram.r32(self.w3c_ent(s2, s3) + 0x2c);
            if a0 != 0 && self.f_12711c(a0, 2, 0, HIT_QUERY) != 0 {
                self.f_126900(HIT_QUERY);
                let c = self.ram.r32(HIT_VEC + 0x1cc);
                let n = vnorm(self.ram.rv4(c.wrapping_add(0x10)));
                self.ram.wv4(s5, n);
                let f1 = if self.ram.rf32(sp + 0x194) < f20 { gpf(&self.ram, 0x7c54) } else { gpf(&self.ram, 0x7c50) };
                let c = self.ram.r32(HIT_VEC + 0x1cc);
                let f0 = self.ram.rf32(c.wrapping_add(0x1c)) + f1;
                let v = vscale(n, f0);
                let e = self.w3c_ent(s2, s3);
                let v = vadd(self.ram.rv4(e + 0x60), v);
                self.ram.wv4(s4, v);
                let s1 = self.f_1902b0(sp + 0x220, 0x19, 0, 1);
                if s1 != 0 {
                    if self.ram.ri32(sp + 0x220) > 0 {
                        self.ram.w32(s1 + 0xc, 1);
                        self.ram.w32(s1 + 0x70, self.ram.r32(s2 + 0x70));
                        self.ram.w32(s1 + 0xd0, self.ram.r32(s2 + 0x98));
                    }
                    let (x, y) = (self.ram.r32(s2 + 0x90), self.ram.r32(s2 + 0x70));
                    let s0 = self.f_1901b8(x, y, 1, 0x100);
                    if s0 != 0 {
                        self.ram.copy(s0 + 0x10, s4, 16);
                        self.ram.copy(s0 + 0x20, s5, 16);
                        self.f_124fa4(s0, s1);
                        let f = self.ram.r32(s0) | 0x100;
                        self.ram.w32(s0, f);
                    }
                }
                if s7 != 0 {
                    let n = self.ram.r32(self.w3c_ent(s2, s3) + 0x28);
                    let v1 = self.ram.r32(n + 4);
                    let v0 = self.ram.r32(n + 8);
                    self.ram.w32(v1.wrapping_add(8), v0);
                    self.ram.w32(v0.wrapping_add(4), v1);
                }
                self.ram.w32(self.w3c_ent(s2, s3) + 0x2c, 0);
                self.ram.w32(self.w3c_ent(s2, s3) + 0x1c, 0);
            }
            s3 += 1;
            if s3 as i32 >= self.ram.ri32(s2 + 0xdc) {
                break;
            }
        }
        0
    }

    /// 0x1a3358 command 11 (0x1a404c): a thrown object (the model instance; the throwing fighter +0x74, the other
    /// +0x78): word 0 starts it (its direction from the fighter's +0x180 / +0x188 in the xz plane, part 1 turned to
    /// it, speed +0x60 60, the bounce counter cleared), word 1 flies it (speed and fall +0x64 / +0x68, the bounce on
    /// the floor with its effects 0x18fea0, the wall hit query, the fighters' reactions). Others: nothing.
    fn w3c_c15_throw(&mut self, s2: u32, sp: u32) -> u32 {
        let p = self.ram.r32(s2 + CMD);
        let v1 = self.ram.r32(p);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        match v1 {
            0 => {
                let s0 = self.ram.r32(s2 + 0x74);
                let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                let a0 = self.f_16e40c(m, 1);
                let f1 = self.ram.rf32(s0 + 0x180);
                self.ram.wf32(s2 + 0x10, f1);
                self.ram.w32(s2 + 0x14, 0);
                self.ram.wf32(s2 + 0x18, self.ram.rf32(s0 + 0x188));
                self.ram.wf32(s2 + 0x1c, 1.0);
                if f1 == self.ram.rf32(s2 + 0x14) {
                    self.ram.wf32(s2 + 0x10, f1 + 1.0);
                }
                let v = vnorm(self.ram.rv4(s2 + 0x10));
                self.ram.wv4(s2 + 0x10, v);
                self.ram.wv4(sp + 0x190, v);
                let f1 = -self.ram.rf32(s2 + 0x18);
                self.ram.wf32(sp + 0x190, f1);
                self.ram.wf32(sp + 0x198, self.ram.rf32(s2 + 0x10));
                let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                let part = a0.wrapping_mul(0xb0).wrapping_add(self.ram.r32(m + 0x14)).wrapping_add(0x70);
                self.ram.wf32(part, f1);
                self.ram.wf32(part + 4, self.ram.rf32(sp + 0x194));
                self.ram.wf32(part + 8, self.ram.rf32(sp + 0x198));
                self.ram.w32(BOUNCES, 0);
                self.ram.wf32(s2 + 0x60, 60.0);
                self.ram.w32(s2 + 0x64, 0);
                self.ram.w32(s2 + 0x68, 0);
                self.ram.w32(s2 + 0x6c, 0);
                0
            }
            1 => self.w3c_c15_fly(s2, sp),
            _ => 0,
        }
    }

    /// 0x1a3358 command 11 word 1 (0x1a4174): the thrown object's flight step.
    fn w3c_c15_fly(&mut self, s2: u32, sp: u32) -> u32 {
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let s4 = self.f_16e40c(m, 1);
        if self.ram.ri16(0x001f_4058) != 0 {
            return 0;
        }
        let d = self.ram.rv4(s2 + 0x10);
        let k = self.ram.rf32(s2 + 0x60);
        self.ram.wv4(sp + 0x1a0, [d[0] * k, d[1] * k, d[2] * k, d[3]]);
        if self.ram.r32(s2 + 0x50) == 0 {
            // Steered by the thrower's held direction (0x2000 / 0x8000 of its +0x36e).
            let a = self.ram.rv4(s2 + 0x10);
            let b = [self.ram.rf32(s2 + 0x18), a[1], a[0], a[3]];
            self.ram.wv4(sp + 0x1b0, b);
            let h = self.ram.r16(self.ram.r32(s2 + 0x74) + 0x36e);
            let k = if h & 0x2000 != 0 {
                Some(gpf(&self.ram, 0x7c4c))
            } else if h & 0x8000 != 0 {
                Some(gpf(&self.ram, 0x7c48))
            } else {
                None
            };
            if let Some(k) = k {
                let a = self.ram.rv4(s2 + 0x10);
                let u = 1.0 - k;
                self.ram.wv4(s2 + 0x10, [b[0] * k + a[0] * u, b[1] * k + a[1] * u, b[2] * k + a[2] * u, b[3]]);
            }
            let v = vnorm(self.ram.rv4(s2 + 0x10));
            self.ram.wv4(s2 + 0x10, v);
        }
        let f1 = self.ram.rf32(s2 + 0x64);
        if f1 < -10.0 {
            let v1 = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
            let f1 = self.ram.rf32(v1 + 0xa4) + self.ram.rf32(s2 + 0x68) + 76.0;
            let f0 = self.w3c_floor();
            if f0 < f1 {
                // The bounce on the floor.
                self.ram.wf32(v1 + 0xa4, f0 - 76.0);
                let v1 = self.ram.r32(s2 + 0x50);
                if v1 == 1 {
                    self.ram.wf32(s2 + 0x64, -56.0);
                    self.ram.wf32(s2 + 0x68, -56.0);
                    self.ram.w32(s2 + 0x50, 2);
                } else if v1 == 2 {
                    self.ram.w32(s2 + 0xcc, 0);
                    let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                    let s0 = sp + 0x1b0;
                    self.ram.copy(s0, m + 0xa0, 16);
                    self.ram.wf32(sp + 0x1b4, self.w3c_floor());
                    let a0 = self.ram.r32(self.ram.r32(s2 + 0x74) + 0x110);
                    self.f_170454(a0, s0);
                    let a0 = self.ram.r32(self.ram.r32(s2 + 0x78) + 0x110);
                    self.f_170454(a0, s0);
                    let a0 = self.ram.r32(s2 + 0x74);
                    let f = self.ram.r32(a0 + 0x13c) | 0x1000_0000;
                    self.ram.w32(a0 + 0x13c, f);
                    let (x, y) = (self.ram.r32(s2 + 0x84), self.ram.r32(self.ram.r32(s2 + 0x7c) + 8));
                    let a2 = self.f_18fea0(x, y, 1, 0x600);
                    if a2 == 0 {
                        return 0;
                    }
                    self.ram.w32(a2 + 0xa4, self.ram.r32(s2 + 0xa4));
                    self.ram.w32(a2 + 0xa0, self.ram.r32(s2 + 0xa0));
                    self.ram.w32(a2 + 0x50, 6);
                    return 0;
                } else {
                    if self.ram.r16(self.ram.r32(s2 + 0x74) + 0x36e) & 0xe0 != 0 {
                        let f0 = self.ram.rf32(s2 + 0x64) - 24.0;
                        let f1 = if f0 < -48.0 {
                            -48.0
                        } else if 0.0 < self.ram.rf32(s2 + 0x64) - 24.0 {
                            0.0
                        } else {
                            self.ram.rf32(s2 + 0x64) - 24.0
                        };
                        self.ram.wf32(s2 + 0x64, f1);
                        self.ram.wf32(s2 + 0x68, f1);
                    } else {
                        let f0 = self.ram.rf32(s2 + 0x64) * gpf(&self.ram, 0x7c44);
                        self.ram.wf32(s2 + 0x64, f0);
                        self.ram.wf32(s2 + 0x68, f0);
                    }
                }
                let (x, y) = (self.ram.r32(s2 + 0x90), self.ram.r32(self.ram.r32(s2 + 0x7c) + 0x1c));
                let a2 = self.f_18fea0(x, y, 2, 0x800);
                if a2 != 0 {
                    let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                    self.ram.wf32(sp + 0x1b0, self.ram.rf32(m + 0xa0));
                    self.ram.wf32(sp + 0x1b4, self.w3c_floor());
                    let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                    self.ram.wf32(sp + 0x1b8, self.ram.rf32(m + 0xa8));
                    self.ram.wf32(sp + 0x1bc, 1.0);
                    self.ram.wv4(sp + 0x1c0, [0.0, 1.0, 0.0, 1.0]);
                    self.ram.copy(a2 + 0x10, sp + 0x1b0, 16);
                    self.ram.copy(a2 + 0x20, sp + 0x1c0, 16);
                }
                let v0 = self.ram.r32(s2 + 0x74);
                let f = self.ram.r32(v0 + 0x13c) | 0x4000_0000;
                self.ram.w32(v0 + 0x13c, f);
            } else {
                let f0 = self.ram.rf32(sp + 0x1a4) + self.ram.rf32(s2 + 0x68);
                self.ram.wf32(sp + 0x1a4, f0);
                let f1 = self.ram.rf32(s2 + 0x68) + gpf(&self.ram, 0x7c40);
                self.ram.wf32(s2 + 0x68, f1);
            }
        } else if self.ram.r32(s2 + 0x50) != 0 {
            self.ram.wf32(s2 + 0x64, -56.0);
            self.ram.wf32(s2 + 0x68, -56.0);
            self.ram.w32(s2 + 0x50, 2);
        } else if self.ram.r16(self.ram.r32(s2 + 0x74) + 0x36e) & 0xe0 != 0 {
            self.ram.wf32(s2 + 0x64, -24.0);
            self.ram.wf32(s2 + 0x68, -24.0);
        }
        // The step, the direction kept, and the wall test.
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let v = vadd(self.ram.rv4(m + 0xa0), self.ram.rv4(sp + 0x1a0));
        self.ram.wv4(m + 0xa0, v);
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        self.ram.copy(s2 + 0x20, m + 0xa0, 16);
        let v = vnorm(self.ram.rv4(sp + 0x1a0));
        self.ram.wv4(s2 + 0x30, v);
        self.ram.w32(s2 + 0x3c, 0);
        let a0 = self.ram.r32(self.ram.r32(s2 + 0xe0) + 0xc);
        if self.f_12711c(a0, 2, 0, HIT_QUERY) != 0 {
            self.f_126900(HIT_QUERY);
            let a0 = self.ram.r32(0x001f_423c);
            if self.ram.r32(a0) & 0x0fc0_0000 != 0 {
                let n = vnorm(self.ram.rv4(a0 + 0x10));
                self.ram.wv4(sp + 0x1d0, n);
                let v1 = self.ram.r32(0x001f_423c);
                let push = vscale(n, self.ram.rf32(v1 + 0x1c));
                self.ram.wv4(sp + 0x1b0, push);
                let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                let v = vadd(self.ram.rv4(m + 0xa0), push);
                self.ram.wv4(m + 0xa0, v);
                let s0 = s2 + 0x10;
                let s3 = sp + 0x1d0;
                self.f_121308(s0, s3, 0.0);
                let s1 = sp + 0x1b0;
                self.ram.copy(s1, s0, 16);
                let f1 = -self.ram.rf32(s2 + 0x18);
                self.ram.wf32(sp + 0x1b0, f1);
                self.ram.wf32(sp + 0x1b8, self.ram.rf32(s2 + 0x10));
                let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                let part = s4.wrapping_mul(0xb0).wrapping_add(self.ram.r32(m + 0x14)).wrapping_add(0x70);
                self.ram.wf32(part, f1);
                self.ram.wf32(part + 4, self.ram.rf32(sp + 0x1b4));
                self.ram.wf32(part + 8, self.ram.rf32(sp + 0x1b8));
                let (x, y) = (self.ram.r32(s2 + 0x90), self.ram.r32(self.ram.r32(s2 + 0x7c) + 0x1c));
                let a2 = self.f_18fea0(x, y, 2, 0x800);
                if a2 != 0 {
                    let v = vscale(self.ram.rv4(s3), 120.0);
                    self.ram.wv4(s1, v);
                    let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                    let v = vsub(self.ram.rv4(m + 0xa0), v);
                    self.ram.wv4(a2 + 0x10, v);
                    self.ram.copy(a2 + 0x20, sp + 0x1d0, 16);
                }
                let v0 = self.ram.r32(s2 + 0x74);
                let f = self.ram.r32(v0 + 0x13c) | 0x2000_0000;
                self.ram.w32(v0 + 0x13c, f);
            }
        }
        let n = self.ram.r32(BOUNCES).wrapping_add(1);
        self.ram.w32(BOUNCES, n);
        if (n as i32) >= 4 {
            let (x, y) = (self.ram.r32(s2 + 0x88), self.ram.r32(self.ram.r32(s2 + 0x7c) + 4));
            let a2 = self.f_18fea0(x, y, 1, 0x800);
            if a2 != 0 {
                self.ram.w32(BOUNCES, 0);
                let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
                self.ram.copy(a2 + 0x10, m + 0xa0, 16);
                self.ram.copy(a2 + 0x20, s2 + 0x30, 16);
            }
        }
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let a0 = self.ram.r32(self.ram.r32(s2 + 0x74) + 0x110);
        self.f_170454(a0, m + 0xa0);
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let a0 = self.ram.r32(self.ram.r32(s2 + 0x78) + 0x110);
        self.f_170454(a0, m + 0xa0);
        self.f_13bf40(self.ram.r32(s2 + 0x74));
        self.f_13bf40(self.ram.r32(s2 + 0x78));
        self.f_13cde0(self.ram.r32(s2 + 0x74));
        self.f_13cde0(self.ram.r32(s2 + 0x78));
        0
    }
}

/// The effects' texture pairs by kind (0x1f75f0: two words per kind).
const EFFECT_TEX: u32 = 0x001f_75f0;

/// The colour bytes of `c` (r, g, b, a: bits 0, 8, 16, 24) as floats.
fn colour4(c: u32) -> [f32; 4] {
    [(c & 0xff) as f32, ((c as i32 >> 8) & 0xff) as f32, ((c as i32 >> 16) & 0xff) as f32, (c >> 24) as i32 as f32]
}

/// The program's signed division by 4 (x + 3 when negative, then shifted).
fn div4(x: i32) -> i32 {
    (if x > -1 { x } else { x.wrapping_add(3) }) >> 2
}

impl Machine {
    /// The rest of 0x1a3358's commands (10..29).
    fn w3c_c15_rest(&mut self, s2: u32, sp: u32, op: u32) -> u32 {
        match op {
            10 => self.w3c_c15_hits(s2, sp),
            11 => self.w3c_c15_throw(s2, sp),
            12 => self.w3c_c15_spray(s2, sp),
            13 => self.w3c_c15_trail(s2),
            14 | 15 => self.w3c_c15_feet(s2, sp),
            16 => self.w3c_c15_land(s2, sp),
            17 => self.w3c_c15_rumble(s2),
            18..=20 => self.w3c_c15_bounce(s2, sp),
            21 | 22 => self.w3c_c15_print(s2, sp),
            _ => 0,
        }
    }

    /// 0x1a3358 command 12 (0x1a4878): a spray from a fighter's bone (the fighter +0x70, the parameters +0x74:
    /// bone, texture kind, colour, life, size, end size, angles): every entry at the bone's position with the kind's
    /// textures, a life between 1/4 and all of the given one, the colour and size; then moving records (mode +0x50 0:
    /// every way, 1: within a cone of the parameters' angles turned by the fighter's root), size fades to the end
    /// size and colour fades to transparent.
    fn w3c_c15_spray(&mut self, s2: u32, sp: u32) -> u32 {
        let s7 = self.ram.r32(s2 + 0x70);
        let s4 = self.ram.r32(s2 + 0x74);
        let s1 = self.ram.r32(s4);
        let s5 = self.ram.r32(s4 + 4);
        let s0 = self.ram.r32(s4 + 8);
        let s3 = self.ram.r32(s4 + 0xc);
        let f20 = self.ram.rf32(s4 + 0x10);
        let f22 = self.ram.rf32(s4 + 0x14);
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        let (x, y, z) = (self.ram.r32(s7 + 0x114), self.ram.r32(s7 + 0x110), self.ram.r32(s4));
        let bone = self.f_19068c(x, y, z);
        self.ram.w32(sp + 0x22c, bone);
        let m = self.ram.r32(s7 + 0x110);
        self.f_16e40c(m, s1);
        self.ram.wv4(sp + 0x190, colour4(s0));
        if self.ram.ri32(s2 + 0xdc) > 0 {
            let t0 = (s5 << 3).wrapping_add(EFFECT_TEX);
            let t1 = ((s5 << 3) | 4).wrapping_add(EFFECT_TEX);
            self.ram.w32(sp + 0x230, t0);
            self.ram.w32(sp + 0x234, t1);
            let mut i: u32 = 0;
            loop {
                let e = self.w3c_ent(s2, i);
                self.ram.w32(e, 0);
                self.ram.w32(self.w3c_ent(s2, i) + 4, 0);
                let v = self.ram.r32(self.ram.r32(sp + 0x230));
                self.ram.w32(self.w3c_ent(s2, i) + 8, v);
                let v = self.ram.r32(self.ram.r32(sp + 0x234));
                self.ram.w32(self.w3c_ent(s2, i) + 0xc, v);
                self.ram.w32(self.w3c_ent(s2, i) + 0x10, 0x20);
                self.ram.w32(self.w3c_ent(s2, i) + 0x14, 0x20);
                self.ram.w32(self.w3c_ent(s2, i) + 0x18, 0);
                let r = self.f_1ebc38();
                let a2 = self.w3c_ent(s2, i);
                let a0 = div4(s3 as i32);
                let v1 = (s3 as i32).wrapping_sub(a0).wrapping_mul((r & 0x7fff) as i32);
                self.ram.wi32(a2 + 0x1c, a0.wrapping_add(div32k(v1)));
                self.ram.wf32(self.w3c_ent(s2, i) + 0x20, f20);
                self.ram.wf32(self.w3c_ent(s2, i) + 0x24, f20);
                let e = self.w3c_ent(s2, i);
                self.ram.copy(e + 0x70, sp + 0x190, 16);
                let b = self.ram.r32(sp + 0x22c);
                self.ram.copy(e + 0x60, b.wrapping_add(0x30), 16);
                i += 1;
                if i as i32 >= self.ram.ri32(s2 + 0xdc) {
                    break;
                }
            }
        }
        self.ram.w32(s2 + 0xcc, s3);
        match self.ram.r32(s2 + 0x50) {
            0 => {
                if self.ram.ri32(s2 + 0xdc) > 0 {
                    let s4b = sp + 0x1a0;
                    let mut i: u32 = 0;
                    loop {
                        let x = rnd_d(self.f_1ebc38(), 512.0, -256.0);
                        self.ram.wf32(sp + 0x1a0, x);
                        let y = rnd_d(self.f_1ebc38(), 512.0, -256.0);
                        self.ram.wf32(sp + 0x1a4, y);
                        let z = rnd_d(self.f_1ebc38(), 512.0, -256.0);
                        self.ram.wf32(sp + 0x1a8, z);
                        self.ram.wf32(sp + 0x1ac, 1.0);
                        let v = vnorm(self.ram.rv4(s4b));
                        self.ram.wv4(s4b, v);
                        self.w3c_spray_mover(s2, sp, i, 0x0020_62e0, 0x0020_62e8);
                        i += 1;
                        if i as i32 >= self.ram.ri32(s2 + 0xdc) {
                            break;
                        }
                    }
                }
            }
            1 => {
                let s0 = sp + 0x190;
                let k = 1.0 / 2048.0;
                let a = self.ram.ri32(s4 + 0x18) as f32 * 180.0 * k - 360.0;
                self.ram.wf32(sp + 0x190, a);
                let b = self.ram.ri32(s4 + 0x1c) as f32 * 180.0 * k - 360.0;
                self.ram.wf32(sp + 0x194, b);
                self.ram.w32(sp + 0x198, 0);
                self.ram.wf32(sp + 0x19c, 1.0);
                self.f_121b64(s0, s0);
                let m = self.ram.r32(self.ram.r32(s7 + 0x110) + 0x1c);
                let v = mulv(&self.ram, m, self.ram.rv4(s0));
                self.ram.wv4(s0, v);
                self.f_1904bc(sp + 0x190, sp + 0x1e0);
                if self.ram.ri32(s2 + 0xdc) > 0 {
                    let s3b = sp + 0x1a0;
                    let mut i: u32 = 0;
                    loop {
                        let x = rnd(self.f_1ebc38(), 120.0, -60.0);
                        self.ram.wf32(sp + 0x1a0, x);
                        let y = rnd(self.f_1ebc38(), 360.0, -180.0);
                        self.ram.wf32(sp + 0x1a4, y);
                        self.ram.w32(sp + 0x1a8, 0);
                        self.ram.wf32(sp + 0x1ac, 1.0);
                        self.f_121b64(s3b, s3b);
                        let v = mulv(&self.ram, sp + 0x1e0, self.ram.rv4(s3b));
                        self.ram.wv4(s3b, v);
                        self.w3c_spray_mover(s2, sp, i, 0x0020_62f0, 0x0020_62f8);
                        i += 1;
                        if i as i32 >= self.ram.ri32(s2 + 0xdc) {
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        // The size fades to the end size, then the colour fades.
        if self.ram.ri32(s2 + 0xdc) > 0 {
            let mut i: u32 = 0;
            loop {
                self.w3c_fader(s2, i, f22);
                i += 1;
                if i as i32 >= self.ram.ri32(s2 + 0xdc) {
                    break;
                }
            }
        }
        self.w3c_colour_tail(s2, sp + 0x190);
        0
    }

    /// 0x1a3358 command 12's moving record for entry `i`: linked (kind 2), its speed rand() (taken after the
    /// record) scaled by the doubles at `k` / `b` times the direction at sp + 0x1a0, its step over -4 x life.
    fn w3c_spray_mover(&mut self, s2: u32, sp: u32, i: u32, k: u32, b: u32) {
        let s0 = self.w3c_mover(s2, i);
        let r = self.f_1ebc38();
        self.w3c_spray_vel(s2, sp, i, s0, r, k, b);
    }

    /// The speed and step of command 12's moving record `s0`.
    fn w3c_spray_vel(&mut self, s2: u32, sp: u32, i: u32, s0: u32, r: u32, k: u32, b: u32) {
        let f = rnd_d(r, dconst(&self.ram, k), dconst(&self.ram, b));
        self.ram.wv4(sp + 0x190, [f, f, f, 1.0]);
        let v = vmul(self.ram.rv4(sp + 0x190), self.ram.rv4(sp + 0x1a0));
        self.ram.wv4(s0 + 0x10, v);
        let e = self.w3c_ent(s2, i);
        let g = -(self.ram.ri32(e + 0x1c) as f32) * 4.0;
        let q = vu_div(1.0, g);
        let v = vscale(self.ram.rv4(s0 + 0x10), q);
        self.ram.wv4(s0 + 0x20, v);
    }

    /// 0x1a3358 command 13 (0x1a5174): a trail from a fighter's bone (the fighter +0x70, the parameters +0x74:
    /// bone, life (kept at +0xcc), texture kind, colour, length, two sizes): the entries take the kind's textures; a
    /// 0x70-byte trail record from the pool (the bone's matrix +0x40, the colour twice, the length and its quarter,
    /// mode +0x50 0 also its shape words), and per entry a linked trail point record (kind 5, 0x60 bytes) with a
    /// random delay below 3/4 of the length.
    fn w3c_c15_trail(&mut self, s2: u32) -> u32 {
        let s0 = self.ram.r32(s2 + 0x70);
        let v1 = self.ram.r32(s2 + 0x74);
        let s1 = self.ram.r32(v1);
        let s7 = self.ram.r32(v1 + 4);
        let s6 = self.ram.r32(v1 + 8);
        let s4 = self.ram.r32(v1 + 0xc);
        let s5 = self.ram.r32(v1 + 0x10);
        let f20 = self.ram.rf32(v1 + 0x14);
        let f21 = self.ram.rf32(v1 + 0x18);
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        let (x, y, z) = (self.ram.r32(s0 + 0x114), self.ram.r32(s0 + 0x110), self.ram.r32(v1));
        let fp = self.f_19068c(x, y, z);
        let m = self.ram.r32(s0 + 0x110);
        self.f_16e40c(m, s1);
        let c = colour4(s4);
        if self.ram.ri32(s2 + 0xdc) > 0 {
            let a3 = (s6 << 3).wrapping_add(EFFECT_TEX);
            let a2 = ((s6 << 3) | 4).wrapping_add(EFFECT_TEX);
            let mut i: u32 = 0;
            loop {
                let e = self.w3c_ent(s2, i);
                self.ram.w32(e, 0);
                self.ram.w32(self.w3c_ent(s2, i) + 4, 0);
                let v = self.ram.r32(a3);
                self.ram.w32(self.w3c_ent(s2, i) + 8, v);
                let v = self.ram.r32(a2);
                self.ram.w32(self.w3c_ent(s2, i) + 0xc, v);
                self.ram.w32(self.w3c_ent(s2, i) + 0x10, 0x20);
                self.ram.w32(self.w3c_ent(s2, i) + 0x14, 0x20);
                self.ram.w32(self.w3c_ent(s2, i) + 0x18, 0);
                i += 1;
                if i as i32 >= self.ram.ri32(s2 + 0xdc) {
                    break;
                }
            }
        }
        // (The program also keeps the colour at sp + 0x1a0; nothing reads it.)
        self.ram.w32(s2 + 0xcc, s7);
        let s1 = self.ram.r32(s2 + 0xbc);
        self.ram.w32(s2 + 0xbc, s1.wrapping_add(0x70));
        self.ram.w32(s1 + 4, 0xffff_ffff);
        self.ram.wi32(s1 + 8, div4(s5 as i32));
        self.ram.w32(s1 + 0xc, s5);
        self.ram.wf32(s1 + 0x18, f20);
        self.ram.wf32(s1 + 0x1c, f21);
        self.ram.w32(s1 + 0x40, fp);
        self.ram.wv4(s1 + 0x20, c);
        self.ram.wf32(s1 + 0x30, c[0]);
        self.ram.wf32(s1 + 0x34, c[1]);
        self.ram.wf32(s1 + 0x38, c[2]);
        self.ram.w32(s1 + 0x3c, 0);
        if self.ram.r32(s2 + 0x50) == 0 {
            self.ram.w16(s1, 1);
            self.ram.w16(s1 + 2, 3);
            self.ram.wf32(s1 + 0x10, gpf(&self.ram, 0x7c3c));
            self.ram.wf32(s1 + 0x14, 0.5);
            self.ram.w32(s1 + 0x44, 0);
        }
        if self.ram.ri32(s2 + 0xdc) <= 0 {
            return 0;
        }
        let mut i: u32 = 0;
        loop {
            let s0 = self.w3c_link(s2, 0x60);
            self.ram.w32(self.w3c_ent(s2, i) + 0x1c, 0);
            self.ram.w32(s0, 5);
            self.ram.w32(s0 + 0x44, s1);
            let e = self.w3c_ent(s2, i);
            self.ram.w32(s0 + 0x48, e);
            let r = self.f_1ebc38();
            let q = div4(s5 as i32);
            let v1 = (s5 as i32).wrapping_sub(q).wrapping_mul((r & 0x7fff) as i32);
            self.ram.wi32(s0 + 0x4c, div32k(v1));
            self.ram.w32(s0 + 0x50, 0);
            self.ram.w32(s0 + 0x54, 0xffff_ffff);
            i += 1;
            if i as i32 >= self.ram.ri32(s2 + 0xdc) {
                break;
            }
        }
        0
    }

    /// 0x1a3358 commands 14 / 15 (0x1a545c): the fighter's (+0xa4) feet (bones 0x33 / 0x2d): unless it is in a
    /// throw (0x30000 of +0x128), down (2 of +0x130) or 0x400 of +0x13c, each foot rising above the ground (+0x15c
    /// less 12) marks it lifted (+0x50 / +0x54) and, after a random wait (+0x58 / +0x5c), starts a dust effect (group
    /// 0x19 key 1 0x1902b0, 0x18fea0 of the +0x94 list); a lifted foot coming down starts a landing effect (key 0,
    /// 0x18fea0 of the +0x90 list, its size +0x60 by the fall, clamped to 0.5 .. gp - 0x7c30) and clears the mark.
    /// The feet's heights are kept at +0x60 / +0x64.
    fn w3c_c15_feet(&mut self, s2: u32, sp: u32) -> u32 {
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        let a0 = self.ram.r32(s2 + 0xa4);
        if self.ram.r32(a0 + 0x128) & 0x30000 != 0 {
            return 0;
        }
        if self.ram.r32(a0 + 0x130) & 2 != 0 {
            return 0;
        }
        if self.ram.r32(a0 + 0x13c) & 0x400 != 0 {
            return 0;
        }
        let v0 = self.f_16e40c(self.ram.r32(a0 + 0x110), 0x33);
        let a0 = self.ram.r32(s2 + 0xa4);
        let m = self.ram.r32(self.ram.r32(a0 + 0x110) + 0x1c);
        self.ram.w32(sp + 0x1a0, (v0 << 6).wrapping_add(m));
        let v0 = self.f_16e40c(self.ram.r32(a0 + 0x110), 0x2d);
        let v1 = self.ram.r32(self.ram.r32(self.ram.r32(s2 + 0xa4) + 0x110) + 0x1c);
        self.ram.w32(sp + 0x1a4, (v0 << 6).wrapping_add(v1));
        let s5 = s2 + 0x50;
        let s4 = sp + 0x1a0;
        let s6 = s2 + 0x60;
        let f21 = gpf(&self.ram, 0x7c38);
        let f20 = gpf(&self.ram, 0x7c34);
        for s3 in 0..2u32 {
            let a0 = s5 + (s3 << 2);
            if self.ram.r32(a0) == 0 {
                let v1 = self.ram.r32(s4 + (s3 << 2));
                let f0 = self.ram.rf32(self.ram.r32(s2 + 0xa4) + 0x15c) - 12.0;
                if self.ram.rf32(v1.wrapping_add(0x34)) < f0 {
                    self.ram.w32(a0, 1);
                }
                let s0 = s5 + ((s3 + 2) << 2);
                let v0 = self.ram.r32(s0).wrapping_sub(1);
                self.ram.w32(s0, v0);
                if (v0 as i32) < 0 {
                    let r = (self.f_1ebc38() & 0x7fff) as i32;
                    let r = (if r > -1 { r } else { r.wrapping_add(0xfff) }) >> 12;
                    self.ram.wi32(s0, r + 8);
                    let s1 = self.f_1902b0(sp + 0x224, 0x19, 4, 1);
                    if s1 != 0 {
                        if self.ram.ri32(sp + 0x224) > 0 {
                            self.ram.w32(s1 + 0xc, 0);
                            self.ram.w32(s1 + 0x70, self.ram.r32(s2 + 0x74));
                            self.ram.w32(s1 + 0xd0, self.ram.r32(s2 + 0x88));
                        }
                        let (x, y) = (self.ram.r32(s2 + 0x94), self.ram.r32(s2 + 0x74));
                        let s0 = self.f_18fea0(x, y, 1, 0x100);
                        if s0 != 0 {
                            self.ram.w32(s0 + 0xa4, self.ram.r32(s2 + 0xa4));
                            self.ram.w32(s0 + 0xa0, self.ram.r32(s2 + 0xa0));
                            self.ram.w32(s0 + 0x70, self.ram.r32(s4 + (s3 << 2)));
                            self.f_124fa4(s0, s1);
                            let f = self.ram.r32(s0) | 0x100;
                            self.ram.w32(s0, f);
                        }
                    }
                }
            } else {
                let v1 = self.ram.r32(s4 + (s3 << 2));
                let f0 = self.ram.rf32(self.ram.r32(s2 + 0xa4) + 0x15c) - 12.0;
                if f0 < self.ram.rf32(v1.wrapping_add(0x34)) {
                    let s1 = self.f_1902b0(sp + 0x224, 0x19, 4, 0);
                    if s1 != 0 {
                        if self.ram.ri32(sp + 0x224) > 0 {
                            self.ram.w32(s1 + 0xc, 0);
                            self.ram.w32(s1 + 0x70, self.ram.r32(s2 + 0x70));
                            self.ram.w32(s1 + 0xd0, self.ram.r32(s2 + 0x88));
                        }
                        let (x, y) = (self.ram.r32(s2 + 0x90), self.ram.r32(s2 + 0x70));
                        let s0 = self.f_18fea0(x, y, 1, 0x180);
                        if s0 != 0 {
                            let a0 = s4 + (s3 << 2);
                            let f1 = self.ram.rf32(self.ram.r32(a0).wrapping_add(0x34)) - self.ram.rf32(s6 + (s3 << 2));
                            self.ram.w32(s0 + 0xa4, self.ram.r32(s2 + 0xa4));
                            self.ram.w32(s0 + 0xa0, self.ram.r32(s2 + 0xa0));
                            self.ram.w32(s0 + 0x70, self.ram.r32(a0));
                            self.ram.w32(s0 + 0x80, self.ram.r32(s2 + 0x80));
                            self.ram.w32(s0 + 0x84, self.ram.r32(s2 + 0x74));
                            let f0 = f1 * f21 + f20;
                            let size = if f0 < 0.5 {
                                0.5
                            } else {
                                let f2 = gpf(&self.ram, 0x7c30);
                                if f2 < f1 * f21 + f20 {
                                    f2
                                } else {
                                    f1 * f21 + f20
                                }
                            };
                            self.ram.wf32(s0 + 0x60, size);
                            self.f_124fa4(s0, s1);
                            let f = self.ram.r32(s0) | 0x100;
                            self.ram.w32(s0, f);
                        }
                    }
                    self.ram.w32(s5 + (s3 << 2), 0);
                }
            }
            let h = self.ram.rf32(self.ram.r32(s4 + (s3 << 2)).wrapping_add(0x34));
            self.ram.wf32(s6 + (s3 << 2), h);
        }
        0
    }

    /// 0x1a3358 command 16 (0x1a577c): each live entry (+0x1c) that has fallen below the fighter's (+0xa4) ground
    /// less 10 ends (life 0) with a splash: group 0x19 key 3 (0x1902b0, the group's object marked 2), an effect
    /// 0x18fea0 of the +0x8c list at the entry's position on the ground.
    fn w3c_c15_land(&mut self, s2: u32, sp: u32) -> u32 {
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        if self.ram.ri32(s2 + 0xdc) <= 0 {
            return 0;
        }
        let f20 = 10.0f32;
        let mut s3: u32 = 0;
        loop {
            let v1 = self.w3c_ent(s2, s3);
            if self.ram.r32(v1 + 0x1c) != 0 {
                let f0 = self.ram.rf32(self.ram.r32(s2 + 0xa4) + 0x15c) - f20;
                if f0 < self.ram.rf32(v1 + 0x64) {
                    self.ram.w32(v1 + 0x1c, 0);
                    let s1 = self.f_1902b0(sp + 0x228, 0x19, 4, 3);
                    if s1 != 0 {
                        if self.ram.ri32(sp + 0x228) > 0 {
                            self.ram.w32(s1 + 0xc, 2);
                            self.ram.w32(s1 + 0x70, self.ram.r32(s2 + 0x84));
                            self.ram.w32(s1 + 0xd0, self.ram.r32(s2 + 0x88));
                        }
                        let (x, y) = (self.ram.r32(s2 + 0x8c), self.ram.r32(s2 + 0x84));
                        let s0 = self.f_18fea0(x, y, 1, 0x80);
                        if s0 != 0 {
                            self.ram.w32(s0 + 0xa4, self.ram.r32(s2 + 0xa4));
                            self.ram.w32(s0 + 0xa0, self.ram.r32(s2 + 0xa0));
                            let e = self.w3c_ent(s2, s3);
                            self.ram.copy(s0 + 0x10, e + 0x60, 16);
                            let f0 = self.ram.rf32(self.ram.r32(s2 + 0xa4) + 0x15c) - f20;
                            self.ram.wf32(s0 + 0x14, f0);
                            self.f_124fa4(s0, s1);
                            let f = self.ram.r32(s0) | 0x100;
                            self.ram.w32(s0, f);
                        }
                    }
                }
            }
            s3 += 1;
            if s3 as i32 >= self.ram.ri32(s2 + 0xdc) {
                break;
            }
        }
        0
    }

    /// 0x1a3358 command 17 (0x1a58a4): +0x50 the size +0x60 times 6 clamped to the command's two words; a big size
    /// (over 2) plays sound 0x300 / 0x40a (the program also passes 0x7f00 and 0, which the port's sound helper does
    /// not take).
    fn w3c_c15_rumble(&mut self, s2: u32) -> u32 {
        let v0 = (self.ram.rf32(s2 + 0x60) * 6.0) as i32;
        let p = self.ram.r32(s2 + CMD);
        let v1 = self.ram.ri32(p);
        let mut a0 = v1;
        if v0 >= v1 {
            let p = self.ram.r32(s2 + CMD);
            a0 = (self.ram.rf32(s2 + 0x60) * 6.0) as i32;
            let v1 = self.ram.ri32(p + 4);
            if v1 < a0 {
                a0 = v1;
            }
        }
        self.ram.wi32(s2 + 0x50, a0);
        if 2.0 < self.ram.rf32(s2 + 0x60) {
            self.f_1c5128(0x300, 0x40a);
        }
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        0
    }

    /// 0x1a3358 commands 18..20 (0x1a5944): a bouncing instance (word 0 the instance, -1 for the object's: then only
    /// when below the count; slots s / g: the velocity +0x10 + 16 s, the gravity and bounce factors at slot g): the
    /// fall added to the velocity, the instance moved (0x1704c4); below the ground (+0xa4's +0x15c plus slot g's x)
    /// it is put back on it, the fall reversed by slot g's z and, when it still moves enough (|x| + |z| below the
    /// double at 0x206300 stops the scatter: the program goes on only below it), the sideways speed scattered by
    /// rand() and the instance's root part (+0x70) turned against the new direction.
    fn w3c_c15_bounce(&mut self, s2: u32, sp: u32) -> u32 {
        let p = self.ram.r32(s2 + CMD);
        let s5 = self.ram.r32(p);
        let s4 = self.ram.ri16(p + 4) as i32 as u32;
        let s6 = self.ram.ri16(p + 6) as i32 as u32;
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let s7 = self.f_16e40c(m, 0);
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        if (s5 as i32) < 0 && (s5 as i32) >= self.ram.ri32(s2 + 0xdc) {
            return 0;
        }
        let a1 = s4 << 4;
        let s1 = s2.wrapping_add(a1);
        let s3 = s2.wrapping_add(s6 << 4);
        let f = self.ram.rf32(s1 + 0x14) + self.ram.rf32(s3 + 0x14);
        self.ram.wf32(s1 + 0x14, f);
        let ent = s5.wrapping_mul(0x18);
        let e = self.ram.r32(s2 + 0xe0);
        let a0 = self.ram.r32(ent.wrapping_add(e) + 8);
        self.f_1704c4(a0, s2.wrapping_add(a1.wrapping_add(0x10)));
        let e = self.ram.r32(s2 + 0xe0);
        let v1 = self.ram.r32(ent.wrapping_add(e) + 8);
        let f1 = self.ram.rf32(self.ram.r32(s2 + 0xa4) + 0x15c) + self.ram.rf32(s3 + 0x10);
        if f1 > self.ram.rf32(v1 + 0xa4) {
            return 0;
        }
        self.ram.wf32(v1 + 0xa4, f1);
        let f = -self.ram.rf32(s3 + 0x18) * self.ram.rf32(s1 + 0x14);
        self.ram.wf32(s1 + 0x14, f);
        let mut d1 = self.ram.rf32(s1 + 0x10) as f64;
        if d1 < 0.0 {
            d1 = 0.0 - d1;
        }
        let mut d0 = self.ram.rf32(s2.wrapping_add(s4 << 4) + 0x18) as f64;
        if d0 < 0.0 {
            d0 = 0.0 - d0;
        }
        if d1 + d0 >= dconst(&self.ram, 0x0020_6300) {
            return 0;
        }
        let v1 = s2.wrapping_add(s4 << 4);
        let v0 = s2.wrapping_add(s6 << 4);
        let mut d = (self.ram.rf32(v1 + 0x14) * self.ram.rf32(v0 + 0x1c)) as f64;
        if d < 0.0 {
            d = 0.0 - d;
        }
        let f20 = d as f32;
        let s0 = s2.wrapping_add(s4 << 4);
        let r = self.f_1ebc38();
        let f21 = -f20;
        let f20 = f20 + f20;
        let f0 = f21 + f20 * (r as i32 as f32) * R31 + self.ram.rf32(s0 + 0x10);
        self.ram.wf32(s0 + 0x10, f0);
        let r = self.f_1ebc38();
        let f20 = f20 * (r as i32 as f32) * R31;
        let f21 = f21 + f20 + self.ram.rf32(s0 + 0x18);
        self.ram.wf32(s0 + 0x18, f21);
        let n = vnorm(self.ram.rv4(s0 + 0x10));
        self.ram.wv4(sp + 0x1a0, n);
        let e = self.ram.r32(s2 + 0xe0);
        let v1 = self.ram.r32(s5.wrapping_mul(0x18).wrapping_add(e) + 8);
        let part = s7.wrapping_mul(0xb0).wrapping_add(self.ram.r32(v1 + 0x14)).wrapping_add(0x70);
        self.ram.wv4(part, vscale(n, -1.0));
        0
    }

    /// 0x1a3358 commands 21 / 22 (0x1a5c04): the instance's part (the command's word, 0x16e40c) record's +0x50
    /// vector copied to the stack and printed by the debug print 0x11ffd8 (format 0x206248).
    fn w3c_c15_print(&mut self, s2: u32, sp: u32) -> u32 {
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let p = self.ram.r32(s2 + CMD);
        let v0 = self.f_16e40c(m, self.ram.r32(p));
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(8));
        let m = self.ram.r32(self.ram.r32(s2 + 0xe0) + 8);
        let a0 = self.ram.r32(self.ram.r32(m + 0x10) + 0x1c);
        let src = v0.wrapping_mul(0x90).wrapping_add(self.ram.r32(a0 + 0x18)).wrapping_add(0x50);
        self.ram.copy(sp + 0x1a0, src, 16);
        self.f_11ffd8(0x0020_6248, sp + 0x1a0);
        0
    }
}

/// The stack frame 0x19e258 runs on (its offsets are the program's).
const FRAME11: u32 = 0x140;

/// The basis the effects build around a direction (`dir` normalized, the identity's x row with its y also set when
/// |dir.y| is not above the double `c`, crossed with `dir` twice): rows x, dir, z, (0, 0, 0, 1).
fn basis(dir: [f32; 4], c: f64) -> [[f32; 4]; 4] {
    let mut r0 = [1.0, 0.0, 0.0, 0.0];
    let mut y = dir[1] as f64;
    if y < 0.0 {
        y = 0.0 - y;
    }
    if y > c {
        r0[0] = 1.0;
    } else {
        r0[1] = 1.0;
    }
    let r0 = vnorm(vcross(r0, dir));
    let r2 = vnorm(vcross(r0, dir));
    [r0, dir, r2, [0.0, 0.0, 0.0, 1.0]]
}

impl Machine {
    /// A colour fade record (kind 0, 0x30 bytes, linked) of entry `i`: +0x24 the life, +0x20 the entry's colour
    /// (+0x70), +0x10 the step `d`.
    fn w3c_cfade(&mut self, o: u32, i: u32, life: u32, d: [f32; 4]) {
        let a1 = self.w3c_link(o, 0x30);
        self.ram.w32(a1, 0);
        self.ram.w32(a1 + 0x24, life);
        let e = self.w3c_ent(o, i);
        self.ram.w32(a1 + 0x20, e.wrapping_add(0x70));
        self.ram.wv4(a1 + 0x10, d);
    }

    /// The colour step from entry `i`'s colour to `to` over `life` frames (VSUB, VDIV / VMULq).
    fn w3c_cstep(&self, o: u32, i: u32, to: [f32; 4], life: f32) -> [f32; 4] {
        let e = self.w3c_ent(o, i);
        vscale(vsub(to, self.ram.rv4(e + 0x70)), vu_div(1.0, life))
    }

    /// A size fade record (kind 3, 0x30 bytes, linked) of entry `i`: +0x20 the life, +0x10 / +0x14 the steps from
    /// the entry's sizes (+0x20 / +0x24) to `tx` / `ty` over the life, +0x18 / +0x1c the sizes' addresses.
    fn w3c_sfade(&mut self, o: u32, i: u32, life: u32, tx: f32, ty: f32) {
        let a1 = self.w3c_link(o, 0x30);
        self.ram.w32(a1, 3);
        self.ram.w32(a1 + 0x20, life);
        let n = life as i32 as f32;
        let e = self.w3c_ent(o, i);
        self.ram.wf32(a1 + 0x10, super::ps2_div(tx - self.ram.rf32(e + 0x20), n));
        self.ram.wf32(a1 + 0x14, super::ps2_div(ty - self.ram.rf32(e + 0x24), n));
        self.ram.w32(a1 + 0x18, e.wrapping_add(0x20));
        self.ram.w32(a1 + 0x1c, e.wrapping_add(0x24));
    }

    /// A moving record (kind 2, 0x40 bytes, linked) of entry `i` with the life `life` (+0x34) and the entry's
    /// position (+0x30 = entry +0x60).
    fn w3c_mover_l(&mut self, o: u32, i: u32, life: u32) -> u32 {
        let a1 = self.w3c_link(o, 0x40);
        self.ram.w32(a1, 2);
        self.ram.w32(a1 + 0x34, life);
        let e = self.w3c_ent(o, i);
        self.ram.w32(a1 + 0x30, e.wrapping_add(0x60));
        a1
    }

    /// A trail point record (kind 5, 0x60 bytes, linked) of entry `i` on the trail record `rec`: the entry's life
    /// cleared, +0x48 the entry, +0x4c a random delay below `span`, +0x54 `k`.
    fn w3c_tpoint(&mut self, o: u32, i: u32, rec: u32, span: impl Fn(&Ram) -> i32, k: u32) {
        let s0 = self.w3c_link(o, 0x60);
        let e = self.w3c_ent(o, i);
        self.ram.w32(e + 0x1c, 0);
        self.ram.w32(s0, 5);
        self.ram.w32(s0 + 0x44, rec);
        self.ram.w32(s0 + 0x48, e);
        let r = self.f_1ebc38();
        let v = span(&self.ram).wrapping_mul((r & 0x7fff) as i32);
        self.ram.wi32(s0 + 0x4c, div32k(v));
        self.ram.w32(s0 + 0x50, 0);
        self.ram.w32(s0 + 0x54, k);
    }

    /// Runs `f` for entry `idx`, or for every entry when `idx` is negative.
    fn w3c_each(&mut self, o: u32, idx: i32, mut f: impl FnMut(&mut Self, u32)) {
        if idx >= 0 {
            f(self, idx as u32);
            return;
        }
        if self.ram.ri32(o + 0xdc) <= 0 {
            return;
        }
        let mut i: u32 = 0;
        loop {
            f(self, i);
            i += 1;
            if i as i32 >= self.ram.ri32(o + 0xdc) {
                break;
            }
        }
    }

    /// 0x19e258: effect command set 11 (the entries' fades and motions: each command for entry i, or every entry
    /// when i is negative; a zero life means the entry's own life +0x1c): 0 / 11 / 13 colour fades (to a colour, to
    /// a slot), 1 / 2 / 12 / 14 size fades (to sizes, a slot, a random size, a float slot), 3..7 moving records
    /// (by slots, random directions, cones around a slot's direction, toward an object), 8 / 9 / 10 trails (their
    /// records and points), 15 / 16 animation records (texture frames, kind 7 / 0xb), 17 / 18 strip records (kind
    /// 0xc, a random direction basis). Always goes on (0).
    pub(crate) fn f_19e258(&mut self, a0: u32) -> u32 {
        let s2 = a0;
        let op = self.w3c_op(s2);
        if op >= 0x13 {
            return 0;
        }
        let sp = frame_enter(&mut self.ram, FRAME11);
        match op {
            0 => self.w3c_c11_colour(s2),
            1 | 2 | 12 | 14 => self.w3c_c11_size(s2, op),
            3 => self.w3c_c11_slots(s2),
            4 => self.w3c_c11_burst(s2),
            5 | 6 => self.w3c_c11_cone(s2, sp, op),
            7 => self.w3c_c11_toward(s2),
            8..=10 => self.w3c_c11_trail(s2, op),
            11 | 13 => self.w3c_c11_colour_to(s2, op),
            15 => self.w3c_c11_anim(s2),
            16 => self.w3c_c11_frames(s2),
            _ => self.w3c_c11_strips(s2, sp, op),
        }
        frame_leave(&mut self.ram, sp, FRAME11);
        0
    }

    /// 0x19e258 command 0 (0x19e2d4): colour fades to the command's colour (words: life, entry; then the colour).
    /// With every entry and a life, the step is taken once from entry 0's colour.
    fn w3c_c11_colour(&mut self, s2: u32) {
        let p = self.ram.r32(s2 + CMD);
        let a3 = self.ram.r32(p);
        let a2 = self.ram.ri32(p + 4);
        let v = p.wrapping_add(8);
        self.ram.w32(s2 + CMD, v);
        let to = self.ram.rv4(v);
        if a2 < 0 {
            if a3 != 0 {
                let d = self.w3c_cstep(s2, 0, to, a3 as i32 as f32);
                self.w3c_each(s2, -1, |m, i| m.w3c_cfade(s2, i, a3, d));
            } else {
                self.w3c_each(s2, -1, |m, i| {
                    let life = m.ram.r32(m.w3c_ent(s2, i) + 0x1c);
                    let d = m.w3c_cstep(s2, i, to, life as i32 as f32);
                    m.w3c_cfade(s2, i, life, d);
                });
            }
        } else {
            let i = a2 as u32;
            let life = if a3 != 0 { a3 } else { self.ram.r32(self.w3c_ent(s2, i) + 0x1c) };
            let d = self.w3c_cstep(s2, i, to, life as i32 as f32);
            self.w3c_cfade(s2, i, life, d);
        }
        let p = self.ram.r32(s2 + CMD);
        self.ram.w32(s2 + CMD, p.wrapping_add(0x10));
    }

    /// 0x19e258 commands 1 (0x19e558: to the command's two sizes), 2 (0x19e7a4: to a position slot's x / y; the
    /// program takes the slot's x for both sizes except for every entry with a life), 12 (0x1a02a0: to a random
    /// size between the command's two) and 14 (0x1a0858: to a float slot +0x60).
    fn w3c_c11_size(&mut self, s2: u32, op: u32) {
        let p = self.ram.r32(s2 + CMD);
        match op {
            1 | 12 => {
                let life = self.ram.r32(p);
                let idx = self.ram.ri32(p + 4);
                let (f2, f3) = (self.ram.rf32(p + 8), self.ram.rf32(p + 0xc));
                self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
                self.w3c_each(s2, idx, |m, i| {
                    let l = if life != 0 { life } else { m.ram.r32(m.w3c_ent(s2, i) + 0x1c) };
                    if op == 1 {
                        m.w3c_sfade(s2, i, l, f2, f3);
                    } else {
                        let r = m.f_1ebc38();
                        let t = f2 + (f3 - f2) * (r as i32 as f32) * R31;
                        m.w3c_sfade(s2, i, l, t, t);
                    }
                });
            }
            2 => {
                let life = self.ram.r32(p);
                let idx = self.ram.ri16(p + 4) as i32;
                let slot = s2.wrapping_add((self.ram.ri16(p + 6) as i32 as u32) << 4);
                self.ram.w32(s2 + CMD, p.wrapping_add(8));
                self.w3c_each(s2, idx, |m, i| {
                    let x = m.ram.rf32(slot.wrapping_add(0x10));
                    if life != 0 && idx < 0 {
                        let y = m.ram.rf32(slot.wrapping_add(0x14));
                        m.w3c_sfade(s2, i, life, x, y);
                    } else {
                        let l = if life != 0 { life } else { m.ram.r32(m.w3c_ent(s2, i) + 0x1c) };
                        m.w3c_sfade(s2, i, l, x, x);
                    }
                });
            }
            _ => {
                let life = self.ram.r32(p);
                let idx = self.ram.ri16(p + 4) as i32;
                let t0 = self.ram.ri16(p + 6) as i32 as u32;
                self.ram.w32(s2 + CMD, p.wrapping_add(8));
                let a = (s2 + 0x60).wrapping_add(t0 << 2);
                self.w3c_each(s2, idx, |m, i| {
                    let l = if life != 0 { life } else { m.ram.r32(m.w3c_ent(s2, i) + 0x1c) };
                    let t = m.ram.rf32(a);
                    m.w3c_sfade(s2, i, l, t, t);
                });
            }
        }
    }

    /// 0x19e258 command 3 (0x19ea10): moving records whose velocity and its step are a position slot scaled by the
    /// command's two factors (words: life, entry, slot; then the factors).
    fn w3c_c11_slots(&mut self, s2: u32) {
        let p = self.ram.r32(s2 + CMD);
        let t2 = self.ram.r32(p);
        let idx = self.ram.ri16(p + 4) as i32;
        let a3 = self.ram.ri16(p + 6) as i32 as u32;
        let k = self.ram.rv4(p + 8);
        self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
        let slot = s2.wrapping_add(a3 << 4).wrapping_add(0x10);
        let s = self.ram.rv4(slot);
        let v10 = [s[0] * k[0], s[1] * k[0], s[2] * k[0], s[3]];
        let v20 = [s[0] * k[1], s[1] * k[1], s[2] * k[1], s[3]];
        self.w3c_each(s2, idx, |m, i| {
            let a1 = m.w3c_mover_l(s2, i, t2);
            m.ram.wv4(a1 + 0x10, v10);
            m.ram.wv4(a1 + 0x20, v20);
        });
    }

    /// 0x19e258 command 4 (0x19ebcc): moving records in random directions (words: life, entry; then the speed and
    /// its step factor).
    fn w3c_c11_burst(&mut self, s2: u32) {
        let p = self.ram.r32(s2 + CMD);
        let s4 = self.ram.r32(p);
        let idx = self.ram.ri32(p + 4);
        let k = self.ram.rv4(p + 8);
        self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
        self.w3c_each(s2, idx, |m, i| {
            let x = rnd(m.f_1ebc38(), 512.0, -256.0);
            let y = rnd(m.f_1ebc38(), 512.0, -256.0);
            let z = rnd(m.f_1ebc38(), 512.0, -256.0);
            let d = vnorm([x, y, z, 1.0]);
            let a1 = m.w3c_mover_l(s2, i, s4);
            m.ram.wv4(a1 + 0x10, [d[0] * k[0], d[1] * k[0], d[2] * k[0], d[3]]);
            m.ram.wv4(a1 + 0x20, [d[0] * k[1], d[1] * k[1], d[2] * k[1], d[3]]);
            m.ram.w32(a1 + 0x1c, 0);
            m.ram.w32(a1 + 0x2c, 0);
        });
    }

    /// 0x19e258 commands 5 (0x19eed8) and 6 (0x19f220): moving records in random directions within a cone around a
    /// position slot's direction (0x1904bc), with a random speed in a range and a step factor. 5: words life, entry,
    /// slot, then (speed min, max, step, cone); 6: life (half), entry and slot (bytes), speed min, max, step, cone
    /// min, max. Command 5 for every entry leaves the angle vector's w 0, for one entry 1.
    fn w3c_c11_cone(&mut self, s2: u32, sp: u32, op: u32) {
        let p = self.ram.r32(s2 + CMD);
        let (life, idx, slot, smin, smax, step, cmin, cmax);
        if op == 5 {
            life = self.ram.r32(p);
            idx = self.ram.ri16(p + 4) as i32;
            slot = self.ram.ri16(p + 6) as i32 as u32;
            let k = self.ram.rv4(p + 8);
            (smin, smax, step) = (k[0], k[1], k[2]);
            (cmin, cmax) = (-k[3], k[3]);
        } else {
            life = self.ram.ri16(p) as i32 as u32;
            idx = self.ram.ri8(p + 2) as i32;
            slot = self.ram.ri8(p + 3) as i32 as u32;
            smin = self.ram.rf32(p + 4);
            smax = self.ram.rf32(p + 8);
            step = self.ram.rf32(p + 0xc);
            cmin = self.ram.rf32(p + 0x10);
            cmax = self.ram.rf32(p + 0x14);
        }
        self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
        let m0 = sp + if op == 5 { 0x50 } else { 0x90 };
        self.f_1904bc(s2.wrapping_add(slot << 4).wrapping_add(0x10), m0);
        let w = if op == 5 && idx < 0 { 0.0 } else { 1.0 };
        self.w3c_each(s2, idx, |m, i| {
            let r = m.f_1ebc38();
            let x = if op == 5 {
                let f0 = cmax;
                -f0 + (f0 + f0) * (r as i32 as f32) * R31
            } else {
                cmin + (cmax - cmin) * (r as i32 as f32) * R31
            };
            let y = rnd(m.f_1ebc38(), 360.0, -180.0);
            m.ram.wv4(sp + 0x10, [x, y, 0.0, w]);
            m.f_121b64(sp + 0x10, sp + 0x10);
            let v = mul3(m.ram.rv4(m0), m.ram.rv4(m0 + 0x10), m.ram.rv4(m0 + 0x20), m.ram.rv4(sp + 0x10));
            m.ram.wv4(sp + 0x10, v);
            let a1 = m.w3c_mover_l(s2, i, life);
            let r = m.f_1ebc38();
            let f0 = if op == 5 { (smax - smin) * (r as i32 as f32) * R31 + smin } else { smin + (smax - smin) * (r as i32 as f32) * R31 };
            m.ram.wv4(a1 + 0x10, [v[0] * f0, v[1] * f0, v[2] * f0, v[3]]);
            m.ram.wv4(a1 + 0x20, [v[0] * step, v[1] * step, v[2] * step, v[3]]);
        });
    }

    /// 0x19e258 command 7 (0x19f54c): moving records toward an object slot's position (+0x70 slots, their +0x30)
    /// with a random speed in a range and a step factor.
    fn w3c_c11_toward(&mut self, s2: u32) {
        let p = self.ram.r32(s2 + CMD);
        let s5 = self.ram.r32(p);
        let idx = self.ram.ri16(p + 4) as i32;
        let a1 = self.ram.ri16(p + 6) as i32 as u32;
        let k = self.ram.rv4(p + 8);
        self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
        let s6 = (s2 + 0x70).wrapping_add(a1 << 2);
        self.w3c_each(s2, idx, |m, i| {
            let t = m.ram.r32(s6).wrapping_add(0x30);
            let e = m.w3c_ent(s2, i);
            let d = vnorm(vsub(m.ram.rv4(t), m.ram.rv4(e + 0x60)));
            let a1 = m.w3c_mover_l(s2, i, s5);
            let r = m.f_1ebc38();
            let f0 = (k[1] - k[0]) * (r as i32 as f32) * R31 + k[0];
            m.ram.wv4(a1 + 0x10, [d[0] * f0, d[1] * f0, d[2] * f0, d[3]]);
            m.ram.wv4(a1 + 0x20, [d[0] * k[2], d[1] * k[2], d[2] * k[2], d[3]]);
            m.ram.w32(a1 + 0x1c, 0);
            m.ram.w32(a1 + 0x2c, 0);
        });
    }

    /// A trail record's two colours from the colour words `c1` (+0x20..) and `c2` (+0x30..).
    fn w3c_trail_colours(&mut self, rec: u32, c1: u32, c2: u32) {
        self.ram.wv4(rec + 0x20, colour4(c1));
        self.ram.wv4(rec + 0x30, colour4(c2));
    }

    /// 0x19e258 commands 8 (0x19f7fc: a trail record (0x70 bytes from the pool) filled from the command, then the
    /// entries' points), 9 (0x19fc00: an empty trail record kept in an object slot, then the points) and 10
    /// (0x19fd70: an object slot's trail record filled from the command, its targets by mode 0..3).
    fn w3c_c11_trail(&mut self, s2: u32, op: u32) {
        let p = self.ram.r32(s2 + CMD);
        match op {
            8 => {
                let s4 = self.ram.ri32(p);
                let s1 = self.ram.r32(s2 + 0xbc);
                self.ram.w32(s2 + 0xbc, s1.wrapping_add(0x70));
                self.ram.w16(s1, self.ram.r16(p + 4));
                self.ram.w16(s1 + 2, self.ram.r16(p + 8));
                for k in [4u32, 8, 0xc] {
                    self.ram.w32(s1 + k, self.ram.r32(p + 8 + k));
                }
                for k in [0x10u32, 0x14, 0x18, 0x1c] {
                    self.ram.wf32(s1 + k, self.ram.rf32(p + 8 + k));
                }
                let (c1, c2) = (self.ram.r32(p + 0x28), self.ram.r32(p + 0x2c));
                self.w3c_trail_colours(s1, c1, c2);
                let k = self.ram.r32(p + 0x30);
                self.ram.w32(s1 + 0x40, self.ram.r32((s2 + 0x70).wrapping_add(k << 2)));
                self.ram.wf32(s1 + 0x44, self.ram.rf32(p + 0x34));
                self.ram.w32(s2 + CMD, p.wrapping_add(0x38));
                self.w3c_each(s2, s4, |m, i| {
                    let k = m.ram.r32(s1 + 4);
                    m.w3c_tpoint(s2, i, s1, |ram| ram.ri32(s1 + 0xc).wrapping_sub(ram.ri32(s1 + 8)), k);
                });
            }
            9 => {
                let s3 = self.ram.ri16(p) as i32;
                let v1 = self.ram.ri16(p + 2) as i32 as u32;
                let s6 = self.ram.ri16(p + 4) as i32 as u32;
                let s5 = self.ram.ri16(p + 6) as i32;
                self.ram.w32(s2 + CMD, p.wrapping_add(8));
                let s4 = self.ram.r32(s2 + 0xbc);
                self.ram.w32(s2 + 0xbc, s4.wrapping_add(0x70));
                self.ram.w32(s2.wrapping_add(v1 << 2).wrapping_add(0x70), s4);
                self.w3c_each(s2, s3, |m, i| m.w3c_tpoint(s2, i, s4, |_| s5, s6));
            }
            _ => {
                let slot = self.ram.ri16(p) as i32 as u32;
                let mode = self.ram.ri16(p + 2) as i32;
                let a0 = self.ram.r32(s2.wrapping_add(slot << 2).wrapping_add(0x70));
                self.ram.w16(a0, self.ram.r16(p + 4));
                self.ram.w16(a0 + 2, self.ram.r16(p + 6));
                self.ram.w32(a0 + 4, self.ram.r32(p + 8));
                self.ram.wi32(a0 + 8, self.ram.ri16(p + 0xc) as i32);
                self.ram.wi32(a0 + 0xc, self.ram.ri16(p + 0xe) as i32);
                for k in [0x10u32, 0x14, 0x18, 0x1c] {
                    self.ram.wf32(a0 + k, self.ram.rf32(p + k));
                }
                let (c1, c2) = (self.ram.r32(p + 0x20), self.ram.r32(p + 0x24));
                self.w3c_trail_colours(a0, c1, c2);
                let q = p.wrapping_add(0x28);
                self.ram.w32(s2 + CMD, q);
                let slot50 = |m: &Self, k: u32| m.ram.r32(s2.wrapping_add(k << 2).wrapping_add(0x50));
                let slot70 = |m: &Self, k: u32| m.ram.r32(s2.wrapping_add(k << 2).wrapping_add(0x70));
                match mode {
                    0 => {
                        let v = slot70(self, self.ram.r32(q));
                        self.ram.w32(a0 + 0x50, v);
                    }
                    1 => {
                        self.ram.w32(a0 + 0x50, self.ram.r32(s2 + 0xa4));
                        let v = slot50(self, self.ram.r32(q));
                        self.ram.w32(a0 + 0x58, v);
                    }
                    2 => {
                        let v = slot70(self, self.ram.r32(q));
                        self.ram.w32(a0 + 0x40, v);
                        let v = slot70(self, self.ram.r32(q + 4));
                        self.ram.w32(a0 + 0x50, v);
                        self.ram.wf32(a0 + 0x44, self.ram.rf32(q + 8));
                    }
                    3 => {
                        self.ram.w32(a0 + 0x50, self.ram.r32(s2 + 0xa4));
                        let v = slot50(self, self.ram.r32(q));
                        self.ram.w32(a0 + 0x58, v);
                        self.ram.wf32(a0 + 0x60, self.ram.rf32(q + 8));
                        self.ram.wf32(a0 + 0x64, self.ram.rf32(q + 0xc));
                    }
                    _ => return,
                }
                self.ram.w32(s2 + CMD, q.wrapping_add(0x10));
            }
        }
    }

    /// 0x19e258 commands 11 (0x19fff4: to the command's colour, each entry from its own) and 13 (0x1a058c: to a
    /// position slot as a colour): colour fades.
    fn w3c_c11_colour_to(&mut self, s2: u32, op: u32) {
        let p = self.ram.r32(s2 + CMD);
        let t1 = self.ram.r32(p);
        let (idx, to) = if op == 11 {
            let idx = self.ram.ri32(p + 4);
            (idx, self.ram.rv4(p + 8))
        } else {
            let idx = self.ram.ri16(p + 4) as i32;
            let t0 = self.ram.ri16(p + 6) as i32 as u32;
            (idx, self.ram.rv4(s2.wrapping_add(t0 << 4).wrapping_add(0x10)))
        };
        self.ram.w32(s2 + CMD, p.wrapping_add(if op == 11 { 0x18 } else { 8 }));
        let f1 = t1 as i32 as f32;
        if idx < 0 {
            self.w3c_each(s2, -1, |m, i| {
                let life = if f1 != 0.0 { t1 } else { m.ram.r32(m.w3c_ent(s2, i) + 0x1c) };
                let d = m.w3c_cstep(s2, i, to, life as i32 as f32);
                m.w3c_cfade(s2, i, life, d);
            });
        } else {
            let i = idx as u32;
            let life = if f1 == 0.0 { self.ram.ri32(self.w3c_ent(s2, i) + 0x1c) as f32 as i32 as u32 } else { t1 };
            let d = self.w3c_cstep(s2, i, to, life as i32 as f32);
            self.w3c_cfade(s2, i, life, d);
        }
    }

    /// 0x19e258 command 15 (0x1a0afc): texture animation records (kind 7, 0x50 bytes, linked) per entry: the life
    /// (or the entry's), the entry's two texture words (+8 / +0xc) kept and pointed at, the frame counts and sizes
    /// of the command (halfwords), a random frame step in a range times two factors.
    fn w3c_c11_anim(&mut self, s2: u32) {
        let p = self.ram.r32(s2 + CMD);
        let h = |m: &Self, k: u32| m.ram.ri16(p + k) as i32;
        let life = h(self, 0);
        let mut s1 = h(self, 2);
        let k44 = h(self, 4);
        let s7 = h(self, 6);
        let s6 = h(self, 8);
        let s5 = h(self, 0xa);
        let k2c = h(self, 0xc);
        let k2e = h(self, 0xe);
        let fp = h(self, 0x10);
        let hi = h(self, 0x12);
        let m0 = h(self, 0x14);
        let m1 = h(self, 0x16);
        self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
        let s4 = if s1 >= 0 {
            s1 + 1
        } else {
            s1 = 0;
            self.ram.ri32(s2 + 0xdc)
        };
        if s1 >= s4 {
            return;
        }
        let span = hi.wrapping_sub(fp);
        loop {
            let i = s1 as u32;
            let s0 = self.w3c_link(s2, 0x50);
            self.ram.w32(s0, 7);
            let l = if life != 0 { life as u32 } else { self.ram.r32(self.w3c_ent(s2, i) + 0x1c) };
            self.ram.w32(s0 + 0x48, l);
            let e = self.w3c_ent(s2, i);
            let a0 = self.ram.r32(e + 8);
            self.ram.w32(s0 + 0x24, a0);
            let v0 = self.ram.r32(e + 0xc);
            self.ram.w32(s0 + 0x28, v0);
            self.ram.w32(s0 + 0x1c, a0);
            self.ram.w32(s0 + 0x20, v0);
            self.ram.w16(s0 + 0x44, k44 as u16);
            self.ram.w32(s0 + 0x10, e.wrapping_add(8));
            self.ram.w32(s0 + 0x14, e.wrapping_add(0xc));
            self.ram.w32(s0 + 0x18, e.wrapping_add(0x1c));
            self.ram.w16(s0 + 0x40, s7 as u16);
            self.ram.w16(s0 + 0x42, s7 as u16);
            self.ram.w16(s0 + 0x38, s6 as u16);
            self.ram.w16(s0 + 0x3a, s5 as u16);
            self.ram.w16(s0 + 0x3c, s6 as u16);
            self.ram.w16(s0 + 0x3e, s5 as u16);
            self.ram.w16(s0 + 0x2c, k2c as u16);
            self.ram.w16(s0 + 0x2e, k2e as u16);
            let r = self.f_1ebc38();
            let v0 = fp.wrapping_add(div32k(span.wrapping_mul((r & 0x7fff) as i32)));
            let v1 = v0.wrapping_mul(m0);
            let v0 = v0.wrapping_mul(m1);
            self.ram.w16(s0 + 0x30, v1 as u16);
            self.ram.w16(s0 + 0x32, v0 as u16);
            self.ram.w16(s0 + 0x34, v1 as u16);
            self.ram.w16(s0 + 0x36, v0 as u16);
            s1 += 1;
            if s1 >= s4 {
                break;
            }
        }
    }

    /// 0x19e258 command 16 (0x1a0cc4): frame records (kind 0xb, 0x40 bytes, linked, each with t1 x 16 bytes more
    /// from the pool) per entry: +0x34 the life (or the entry's), +0x14 an object slot's (or the object's +0xd8),
    /// +0x18 the entry, the command's halfwords and two floats.
    fn w3c_c11_frames(&mut self, s2: u32) {
        let p = self.ram.r32(s2 + CMD);
        let t0 = self.ram.ri16(p) as i32;
        let mut a1 = self.ram.ri16(p + 2) as i32;
        let t2 = self.ram.ri16(p + 4) as i32;
        let t1 = self.ram.ri16(p + 6) as i32;
        let t7 = self.ram.ri16(p + 8);
        let t6 = self.ram.ri16(p + 0xa);
        let a0 = self.ram.ri16(p + 0xc) as i32;
        let f1 = self.ram.rf32(p + 0x10);
        let f0 = self.ram.rf32(p + 0x14);
        self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
        let a3 = if a1 >= 0 {
            (a1 + 1) as i16 as i32
        } else {
            a1 = 0;
            self.ram.ri16(s2 + 0xdc) as i32
        };
        if a1 >= a3 {
            return;
        }
        let t5 = (t1 as u32) << 4;
        let t4 = (s2 + 0x70).wrapping_add((t2 as u32) << 2);
        let t3 = a0 + 2;
        loop {
            let i = a1 as u32;
            let r = self.w3c_link(s2, 0x40);
            self.ram.w32(r, 0xb);
            self.ram.w32(r + 0x10, 0);
            if t0 != 0 {
                self.ram.w16(r + 0x34, t0 as u16);
            } else {
                let v = self.ram.r16(self.w3c_ent(s2, i) + 0x1c);
                self.ram.w16(r + 0x34, v);
            }
            let b = self.ram.r32(s2 + 0xbc);
            self.ram.w32(r + 0x1c, b);
            let b = self.ram.r32(s2 + 0xbc);
            self.ram.w32(s2 + 0xbc, t5.wrapping_add(b));
            let v = if t2 >= 0 { self.ram.r32(t4) } else { self.ram.r32(s2 + 0xd8) };
            self.ram.w32(r + 0x14, v);
            self.ram.w32(r + 0x18, self.w3c_ent(s2, i));
            self.ram.w16(r + 0x28, t1 as u16);
            self.ram.w16(r + 0x2a, 0);
            self.ram.w16(r + 0x2c, 0);
            self.ram.w16(r + 0x2e, t7 as u16);
            self.ram.w16(r + 0x30, t6 as u16);
            self.ram.w16(r + 0x32, t3 as u16);
            self.ram.wf32(r + 0x20, f1);
            a1 = (a1 + 1) as i16 as i32;
            self.ram.wf32(r + 0x24, f0);
            if a1 >= a3 {
                break;
            }
        }
    }

    /// The common part of 0x19e258 commands 17 / 18 for a new strip record `s3` (kind 0xc, 0x80 bytes, linked):
    /// +0x5c its `n` x 16 bytes from the pool, +0x70 n, +0x54 the object's model, +0x58 the entry.
    fn w3c_strip_pool(&mut self, s2: u32, s3: u32, i: u32, n: i32) {
        let b = self.ram.r32(s2 + 0xbc);
        self.ram.w32(s3 + 0x5c, b);
        let b = self.ram.r32(s2 + 0xbc);
        self.ram.w32(s2 + 0xbc, ((n as u32) << 4).wrapping_add(b));
        self.ram.w16(s3 + 0x70, n as u16);
        self.ram.w16(s3 + 0x72, 0);
        self.ram.w32(s3 + 0x54, self.ram.r32(s2 + 0xd8));
        self.ram.w32(s3 + 0x58, self.w3c_ent(s2, i));
    }

    /// A random unit direction for the strips (rand() * 2 * 2^-31 - 1 for x, y, z; the w the stack had).
    fn w3c_rand_dir(&mut self, v: u32) {
        for k in 0..3u32 {
            let r = self.f_1ebc38() as i32 as f32;
            self.ram.wf32(v + 4 * k, (r + r) * R31 + -1.0);
        }
    }

    /// The strip record's basis (+0x10, 4 rows) around the direction at `v` (identity, row 1 the normalized
    /// direction, rows 0 / 2 crossed; `c` the double the direction's y is held against).
    fn w3c_strip_basis(&mut self, s3: u32, v: u32, c: u32) {
        let dir = vnorm(self.ram.rv4(v));
        let m = basis(dir, dconst(&self.ram, c));
        for (k, row) in m.iter().enumerate() {
            self.ram.wv4(s3 + 0x10 + 0x10 * k as u32, *row);
        }
    }

    /// 0x19e258 commands 17 (0x1a0e00: the command's parameters, the direction a position slot's or random) and 18
    /// (0x1a131c: the parameters of an object slot's record, a random direction): strip records per entry.
    fn w3c_c11_strips(&mut self, s2: u32, sp: u32, op: u32) {
        let p = self.ram.r32(s2 + CMD);
        if op == 17 {
            let fp = self.ram.ri8(p) as i32;
            let mut s4 = self.ram.ri8(p + 1) as i32;
            let a1 = self.ram.ri16(p + 2) as i32;
            let n74 = self.ram.ri16(p + 4) as i32;
            let slot = self.ram.ri16(p + 6) as i32;
            let k = self.ram.rv4(p + 8);
            self.ram.w32(s2 + CMD, p.wrapping_add(0x18));
            let s7 = if s4 >= 0 {
                (s4 + 1) as i16 as i32
            } else {
                s4 = 0;
                self.ram.ri16(s2 + 0xdc) as i32
            };
            if s4 >= s7 {
                return;
            }
            let half = (a1 + ((a1 as u32 >> 31) as i32)) >> 1;
            let rest = a1 - half;
            let s6 = s2.wrapping_add((slot as u32) << 4).wrapping_add(0x10);
            loop {
                let i = s4 as u32;
                let s3 = self.w3c_link(s2, 0x80);
                self.ram.w32(s3, 0xc);
                self.ram.w32(s3 + 0x50, 0);
                if fp != 0 {
                    self.ram.w16(s3 + 0x76, fp as u16);
                } else {
                    let v = self.ram.r16(self.w3c_ent(s2, i) + 0x1c);
                    self.ram.w16(s3 + 0x76, v);
                }
                let r = self.f_1ebc38();
                let n = (half + div32k(rest.wrapping_mul((r & 0x7fff) as i32))) as i16 as i32;
                self.w3c_strip_pool(s2, s3, i, n);
                if slot < 0 {
                    self.w3c_rand_dir(sp + 0x10);
                    self.w3c_strip_basis(s3, sp + 0x10, 0x0020_6130);
                } else {
                    self.w3c_strip_basis(s3, s6, 0x0020_6138);
                }
                self.w3c_strip_tail(s3, n74, k[0], k[1], k[2]);
                s4 = (s4 + 1) as i16 as i32;
                if s4 >= s7 {
                    break;
                }
            }
        } else {
            let mut s4 = self.ram.ri32(p);
            let k = self.ram.r32(p + 4);
            let v1 = self.ram.r32(s2.wrapping_add(k << 2).wrapping_add(0x70));
            let life = self.ram.r32(v1);
            let fp = self.ram.ri32(v1 + 4);
            let n74 = self.ram.ri32(v1 + 8);
            let (f21, f25, f24) = (self.ram.rf32(v1 + 0xc), self.ram.rf32(v1 + 0x10), self.ram.rf32(v1 + 0x14));
            self.ram.w32(s2 + CMD, p.wrapping_add(8));
            let s7 = if s4 >= 0 {
                s4 + 1
            } else {
                s4 = 0;
                self.ram.ri32(s2 + 0xdc)
            };
            if s4 >= s7 {
                return;
            }
            let s6 = (fp + ((fp as u32 >> 31) as i32)) >> 1;
            loop {
                let i = s4 as u32;
                let s3 = self.w3c_link(s2, 0x80);
                self.ram.w32(s3, 0xc);
                self.ram.w32(s3 + 0x50, 0);
                self.ram.w16(s3 + 0x76, life as u16);
                let r = self.f_1ebc38();
                let n = s6.wrapping_add(div32k(fp.wrapping_sub(s6).wrapping_mul((r & 0x7fff) as i32)));
                self.w3c_strip_pool(s2, s3, i, n);
                self.w3c_rand_dir(sp + 0xf0);
                self.w3c_strip_basis(s3, sp + 0xf0, 0x0020_6140);
                s4 += 1;
                self.w3c_strip_tail(s3, n74, f21, f25, f24);
                if s4 >= s7 {
                    break;
                }
            }
        }
    }

    /// The end of a strip record: +0x74 a random count 1..n74, +0x60 a random value between `lo` and `hi`, +0x64
    /// `z`, +0x68 1, +0x6c 0.
    fn w3c_strip_tail(&mut self, s3: u32, n74: i32, lo: f32, hi: f32, z: f32) {
        let r = self.f_1ebc38();
        let v = div32k((n74 - 1).wrapping_mul((r & 0x7fff) as i32)) + 1;
        self.ram.w16(s3 + 0x74, v as u16);
        let r = self.f_1ebc38();
        self.ram.wf32(s3 + 0x60, lo + (hi - lo) * (r as i32 as f32) * R31);
        self.ram.wf32(s3 + 0x64, z);
        self.ram.wf32(s3 + 0x68, 1.0);
        self.ram.w32(s3 + 0x6c, 0);
    }
}
