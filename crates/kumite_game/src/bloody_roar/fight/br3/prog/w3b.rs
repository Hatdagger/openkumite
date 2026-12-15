//! The PS2 game's code ported by address (engine addition, `prog`): functions the third porting wave needed.
//!
//! Three of the effect objects' command interpreters (the function-pointer table at 0x1f7510 that the effect task
//! 0x190aa8 runs; each takes the effect object, reads one command word at its command pointer +0xd0, carries it out
//! and gives 0, so that the task goes on with the next command):
//! - 0x196dc8: the commands on the effect's model parts (each instance at +0xe0, 0x18 bytes: +8 its model object,
//!   whose +0x14 is the parts' records (0xb0 bytes: +0x50, +0x60, +0x70 vectors, +0x7c a twist), +0x14 the parts'
//!   angle vectors (0x10 bytes)): set, add, randomise, aim, blend;
//! - 0x1990a8: the commands on the effect's sprite particles (+0xe4, 0x80 bytes each: +0 draw flags, +4 texture
//!   slot, +8..+0x14 sizes, +0x18 a turn, +0x1c a life, +0x20/+0x24 the size, +0x60 the position, +0x70 the colour)
//!   and their drawing (the billboards of the 2D library);
//! - 0x19b078: the commands that start the effect's tweens: records taken from the pool at +0xbc and linked into the
//!   list whose head is at +0xe8 (tail +0xf0), which the effect's update steps (type 0: a vector added to a target
//!   each frame for +0x24 frames; 2, 6, 8, 9, 10: the other kinds, their fields as the program fills them).
//!
//! Their callees without a port elsewhere: 0x1904bc (an orthonormal basis from a direction) and 0x19068c (a model's
//! bone record by the motion's part number).
//!
//! Stack buffers handed to other functions are kept in the game's RAM, on the shared stack of the ported code (the
//! frame helpers below, as in `b13b`).
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return)]

use super::super::ram::Ram;
use super::super::Machine;
use super::ps2_div;

/// The word holding the stack pointer of the stack buffers (0: not used yet, the stack starts at `STACK_TOP`).
const STACK_PTR: u32 = 0x01ff_fff0;
/// The top of the stack buffers (the program's stack is the last MiB of RAM).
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

/// rand()'s result as the program converts it (cvt.s.w) times 2^-31 (0x30000000): the factor of a random value.
const K31: f32 = 4.656613e-10;

/// VU0's x*x + y*y + z*z (VMUL.xyz, VADDy.x, VADDz.x).
fn vsq(v: [f32; 4]) -> f32 {
    let x = v[0] * v[0] + v[1] * v[1];
    x + v[2] * v[2]
}

/// The program's VU0 normalize: xyz times 1 / their length (VSQRT, VDIV), w 0.
fn vnorm(v: [f32; 4]) -> [f32; 4] {
    let q = ps2_div(1.0, vsq(v).sqrt());
    [v[0] * q, v[1] * q, v[2] * q, 0.0]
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

/// VMULx.xyz: xyz times k, w kept.
fn vscale3(a: [f32; 4], k: f32) -> [f32; 4] {
    [a[0] * k, a[1] * k, a[2] * k, a[3]]
}

/// The rows r0, r1, r2 combined by v's x, y, z (VMULAx, VMADDAy, VMADDz): r0 vx + r1 vy + r2 vz, all four lanes.
fn vcombine(r0: [f32; 4], r1: [f32; 4], r2: [f32; 4], v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| {
        let acc = r0[i] * v[0] + r1[i] * v[1];
        acc + r2[i] * v[2]
    })
}

/// x / 32768 rounded toward zero (the program's `sra 15` after adding 0x7fff to a negative x).
fn div15(x: i32) -> i32 {
    (if x < 0 { x.wrapping_add(0x7fff) } else { x }) >> 15
}

impl Machine {
    /// The effect object's command pointer (+0xd0).
    fn w3b_cmd(&self, o: u32) -> u32 {
        self.ram.r32(o + 0xd0)
    }

    fn w3b_set_cmd(&mut self, o: u32, v: u32) {
        self.ram.w32(o + 0xd0, v);
    }

    /// The effect object's instance count (+0xdc).
    fn w3b_count(&self, o: u32) -> i32 {
        self.ram.ri32(o + 0xdc)
    }

    /// The effect object's instance record i (+0xe0, 0x18 bytes each).
    fn w3b_inst(&self, o: u32, i: u32) -> u32 {
        self.ram.r32(o + 0xe0).wrapping_add(i.wrapping_mul(0x18))
    }

    /// The model part record `slot` (0xb0 bytes) of instance i's model.
    fn w3b_part(&self, o: u32, i: u32, slot: u32) -> u32 {
        let m = self.ram.r32(self.w3b_inst(o, i) + 8);
        slot.wrapping_mul(0xb0).wrapping_add(self.ram.r32(m + 0x14))
    }

    /// The part `slot`'s angle vector (0x10 bytes) of instance i (the instance's +0x14).
    fn w3b_angle(&self, o: u32, i: u32, slot: u32) -> u32 {
        slot.wrapping_mul(0x10).wrapping_add(self.ram.r32(self.w3b_inst(o, i) + 0x14))
    }

    /// The part `slot`'s vector of instance i's other array (the instance's +0x10, 0x10 bytes each).
    fn w3b_vec10(&self, o: u32, i: u32, slot: u32) -> u32 {
        slot.wrapping_mul(0x10).wrapping_add(self.ram.r32(self.w3b_inst(o, i) + 0x10))
    }

    /// Instance i's model object.
    fn w3b_model(&self, o: u32, i: u32) -> u32 {
        self.ram.r32(self.w3b_inst(o, i) + 8)
    }

    /// The motion slot's part index (0x16e40c) in the first instance's model.
    fn w3b_slot(&mut self, o: u32, key: u32) -> u32 {
        let m = self.ram.r32(self.ram.r32(o + 0xe0) + 8);
        self.f_16e40c(m, key)
    }

    /// The effect object's vector k (+0x10, 0x10 bytes each).
    fn w3b_ovec(o: u32, k: i32) -> u32 {
        o.wrapping_add((k as u32).wrapping_mul(0x10)).wrapping_add(0x10)
    }

    /// The effect object's pointer k (+0x70, words).
    fn w3b_optr(&self, o: u32, k: i32) -> u32 {
        self.ram.r32(o.wrapping_add((k as u32).wrapping_mul(4)).wrapping_add(0x70))
    }

    /// rand() as the program converts it (cvt.s.w).
    fn w3b_rand(&mut self) -> f32 {
        self.f_1ebc38() as i32 as f32
    }

    /// The instances a command applies to: all (index < 0) or the one given.
    fn w3b_targets(&self, o: u32, idx: i32) -> std::ops::Range<u32> {
        if idx < 0 {
            0..self.w3b_count(o).max(0) as u32
        } else {
            idx as u32..idx as u32 + 1
        }
    }

    // ---- 0x196dc8: the model parts' commands

    /// 0x196dc8: one command on the effect's model parts (the command word at +0xd0 picks it; arguments follow,
    /// most as (instance index (< 0: all instances), the motion slot naming the part) and then the data): set or add
    /// to the parts' +0x50 / +0x60 / +0x70 vectors, set their angle vectors from the +0x70 direction (0x121ac4) or the
    /// reverse (0x121b64), random directions, twists (+0x7c), aiming at other objects, a blend toward a vector.
    /// Always 0 (the task goes on with the next command).
    pub(crate) fn f_196dc8(&mut self, a0: u32) -> u32 {
        let o = a0;
        let c = self.w3b_cmd(o);
        let op = self.ram.r32(c);
        self.w3b_set_cmd(o, c + 4);
        if op >= 0x1d {
            return 0;
        }
        let sp = frame_enter(&mut self.ram, 0x120);
        self.f_196dc8_op(o, op, sp);
        frame_leave(&mut self.ram, sp, 0x120);
        0
    }

    fn f_196dc8_op(&mut self, o: u32, op: u32, sp: u32) {
        match op {
            // the parts' +0x60 / +0x50 set to the command's vector
            0 | 1 => {
                let off = if op == 0 { 0x60 } else { 0x50 };
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                let src = self.w3b_cmd(o);
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_part(o, i, slot);
                    self.ram.copy(p + off, src, 16);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the parts' +0x70 set to the command's vector, the angles from it
            2 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                let src = self.w3b_cmd(o) + 8;
                self.w3b_set_cmd(o, src);
                if idx < 0 {
                    self.f_121ac4(sp, src);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        self.ram.copy(p + 0x70, src, 16);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp, 16);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    self.ram.copy(p + 0x70, src, 16);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    self.f_121ac4(a, p + 0x70);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the parts' +0x60 / +0x50 set to the effect's vector k
            3 | 4 => {
                let off = if op == 3 { 0x60 } else { 0x50 };
                let (idx, k, slot) = self.f_196dc8_args16(o);
                let src = Self::w3b_ovec(o, k);
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_part(o, i, slot);
                    self.ram.copy(p + off, src, 16);
                }
            }
            // the parts' +0x70 set to the effect's vector k, the angles from it
            5 => {
                let (idx, k, slot) = self.f_196dc8_args16(o);
                let src = Self::w3b_ovec(o, k);
                if idx < 0 {
                    self.f_121ac4(sp, src);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        self.ram.copy(p + 0x70, src, 16);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp, 16);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    self.ram.copy(p + 0x70, src, 16);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    self.f_121ac4(a, src);
                }
            }
            // a random direction in a cone (half angle f) around the effect's vector k: +0x70 and the angles
            6 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                let c = self.w3b_cmd(o);
                let k = self.ram.ri32(c + 8);
                let f = self.ram.rf32(c + 0xc);
                self.w3b_set_cmd(o, c + 0x18);
                self.f_1904bc(Self::w3b_ovec(o, k), sp + 0x10);
                for i in self.w3b_targets(o, idx) {
                    let r = self.w3b_rand();
                    self.ram.wf32(sp, -f + (f + f) * r * K31);
                    let r = self.w3b_rand();
                    self.ram.wf32(sp + 4, r * 360.0 * K31 + -180.0);
                    self.ram.w32(sp + 8, 0);
                    self.ram.wf32(sp + 0xc, 1.0);
                    self.f_121b64(sp, sp);
                    let v = vcombine(self.ram.rv4(sp + 0x10), self.ram.rv4(sp + 0x20), self.ram.rv4(sp + 0x30), self.ram.rv4(sp));
                    self.ram.wv4(sp, v);
                    let p = self.w3b_part(o, i, slot);
                    self.ram.copy(p + 0x70, sp, 16);
                    let a = self.w3b_angle(o, i, slot);
                    self.f_121ac4(a, sp);
                }
            }
            // the parts' +0x70 set to the +0x10 vector of the object at the effect's pointer k, the angles from it
            7 => {
                let (idx, k, slot) = self.f_196dc8_args16(o);
                if idx < 0 {
                    let q = self.w3b_optr(o, k);
                    self.f_121ac4(sp + 0x50, q + 0x10);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        self.ram.copy(p + 0x70, q + 0x10, 16);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp + 0x50, 16);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    let q = self.w3b_optr(o, k);
                    self.ram.copy(p + 0x70, q + 0x10, 16);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    let q = self.w3b_optr(o, k);
                    self.f_121ac4(a, q + 0x10);
                }
            }
            // a random direction (a random point of the cube -256..256 normalised): +0x70 and the angles
            8 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                let v = sp + 0x50;
                for i in self.w3b_targets(o, idx) {
                    let r = self.w3b_rand();
                    self.ram.wf32(v, r * 512.0 * K31 + -256.0);
                    let r = self.w3b_rand();
                    self.ram.wf32(v + 4, r * 512.0 * K31 + -256.0);
                    let r = self.w3b_rand();
                    self.ram.wf32(v + 8, r * 512.0 * K31 + -256.0);
                    self.ram.w32(v + 0xc, 0);
                    let p = self.w3b_part(o, i, slot);
                    let n = vnorm(self.ram.rv4(v));
                    self.ram.wv4(p + 0x70, n);
                    let a = self.w3b_angle(o, i, slot);
                    self.f_121ac4(a, v);
                }
            }
            // a random twist lo..hi (+0x7c), the angles again
            9 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                let c = self.w3b_cmd(o);
                let lo = self.ram.rf32(c + 8);
                let hi = self.ram.rf32(c + 0xc);
                self.w3b_set_cmd(o, c + 0x18);
                for i in self.w3b_targets(o, idx) {
                    let r = self.w3b_rand();
                    let p = self.w3b_part(o, i, slot);
                    self.ram.wf32(p + 0x7c, lo + (hi - lo) * r * K31);
                    let a = self.w3b_angle(o, i, slot);
                    let p = self.w3b_part(o, i, slot);
                    self.f_121ac4(a, p + 0x70);
                }
            }
            // the parts' +0x70 set to the direction of the vector at 0x1f4510, the angles from it
            0xa => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                let n = vnorm(self.ram.rv4(0x001f_4510));
                self.ram.wv4(sp + 0x50, n);
                if idx < 0 {
                    self.f_121ac4(sp, sp + 0x50);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        self.ram.copy(p + 0x70, sp + 0x50, 16);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp, 16);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    self.ram.copy(p + 0x70, sp + 0x50, 16);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    self.f_121ac4(a, sp + 0x50);
                }
            }
            // the command's vector added to the parts' +0x60 / +0x50
            0xb | 0xc => {
                let off = if op == 0xb { 0x60 } else { 0x50 };
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                let src = self.w3b_cmd(o);
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_part(o, i, slot) + off;
                    let v = vadd(self.ram.rv4(p), self.ram.rv4(src));
                    self.ram.wv4(p, v);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the effect's vector k added to the parts' +0x60 / +0x50
            0xd | 0xe => {
                let off = if op == 0xd { 0x60 } else { 0x50 };
                let (idx, k, slot) = self.f_196dc8_args16(o);
                let src = Self::w3b_ovec(o, k);
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_part(o, i, slot) + off;
                    let v = vadd(self.ram.rv4(p), self.ram.rv4(src));
                    self.ram.wv4(p, v);
                }
            }
            // the parts' +0x70 direction set from their angles (0x121b64)
            0xf => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_part(o, i, slot);
                    let a = self.w3b_angle(o, i, slot);
                    self.f_121b64(p + 0x70, a);
                }
            }
            // a random point of the box (x lo..hi, y lo..hi, z lo..hi), w 1: the parts' +0x60
            0x10 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                for i in self.w3b_targets(o, idx) {
                    for (k, off) in [(0u32, 8u32), (4, 0x10), (8, 0x18)] {
                        let r = self.w3b_rand();
                        let c = self.w3b_cmd(o);
                        let lo = self.ram.rf32(c + off);
                        let hi = self.ram.rf32(c + off + 4);
                        self.ram.wf32(sp + k, (hi - lo) * r * K31 + lo);
                    }
                    self.ram.wf32(sp + 0xc, 1.0);
                    let p = self.w3b_part(o, i, slot);
                    self.ram.copy(p + 0x60, sp, 16);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x28);
            }
            // the twist (+0x7c) set to the command's float / the effect's float k, or the float added; the angles
            0x11..=0x14 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri16(c) as i32;
                let slot = self.w3b_slot(o, self.ram.ri16(c + 2) as u32);
                let from_obj = op == 0x12 || op == 0x14;
                let add = op >= 0x13;
                let mut k = 0;
                if from_obj {
                    k = self.ram.ri32(self.w3b_cmd(o) + 4);
                } else {
                    self.w3b_set_cmd(o, self.w3b_cmd(o) + 4);
                }
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_part(o, i, slot);
                    let bits = if from_obj { self.ram.r32(o.wrapping_add((k as u32).wrapping_mul(4)) + 0x60) } else { self.ram.r32(self.w3b_cmd(o)) };
                    if add {
                        let v = self.ram.rf32(p + 0x7c) + f32::from_bits(bits);
                        self.ram.wf32(p + 0x7c, v);
                    } else {
                        self.ram.w32(p + 0x7c, bits);
                    }
                    let a = self.w3b_angle(o, i, slot);
                    let p = self.w3b_part(o, i, slot);
                    self.f_121ac4(a, p + 0x70);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + if from_obj { 8 } else { 4 });
            }
            // the parts' +0x70 xyz aimed from the object at pointer b to the object at pointer a (their +0x30)
            0x15 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri16(c) as i32;
                let ka = self.ram.ri16(c + 4) as i32;
                let kb = self.ram.ri16(c + 6) as i32;
                let slot = self.w3b_slot(o, self.ram.ri16(c + 2) as u32);
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                let pa = self.w3b_optr(o, ka) + 0x30;
                let pb = self.w3b_optr(o, kb) + 0x30;
                let d = vsub(self.ram.rv4(pa), self.ram.rv4(pb));
                self.ram.wv4(sp + 0x60, d);
                let n = vnorm(self.ram.rv4(sp + 0x60));
                self.ram.wv4(sp + 0x60, n);
                if idx < 0 {
                    self.f_121ac4(sp + 0x70, sp + 0x60);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        self.ram.copy(p + 0x70, sp + 0x60, 12);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp + 0x70, 12);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    self.ram.copy(p + 0x70, sp + 0x60, 12);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    self.f_121ac4(a, sp + 0x60);
                }
            }
            // the parts' +0x60 / +0x50 xyz set to the effect's vector k
            0x16 | 0x17 => {
                let off = if op == 0x16 { 0x60 } else { 0x50 };
                let (idx, k, slot) = self.f_196dc8_args16(o);
                let src = Self::w3b_ovec(o, k);
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_part(o, i, slot);
                    self.ram.copy(p + off, src, 12);
                }
            }
            // the parts' +0x70 xyz set to the effect's vector k, the angles from it
            0x18 => {
                let (idx, k, slot) = self.f_196dc8_args16(o);
                let src = Self::w3b_ovec(o, k);
                if idx < 0 {
                    self.f_121ac4(sp + 0x60, src);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        self.ram.copy(p + 0x70, src, 12);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp + 0x60, 16);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    self.ram.copy(p + 0x70, src, 12);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    self.f_121ac4(a, src);
                }
            }
            // the parts' +0x70 xyz set to the direction of the vector at 0x1f4510, the angles from it
            0x19 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let slot = self.w3b_slot(o, self.ram.r32(c + 4));
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                let n = vnorm(self.ram.rv4(0x001f_4510));
                self.ram.wv4(sp + 0x60, n);
                if idx < 0 {
                    self.f_121ac4(sp + 0x70, sp + 0x60);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        self.ram.copy(p + 0x70, sp + 0x60, 12);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp + 0x70, 16);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    self.ram.copy(p + 0x70, sp + 0x60, 12);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    self.f_121ac4(a, sp + 0x60);
                }
            }
            // the parts' +0x70 xyz set to the +0x10 vector of the object at the effect's pointer k, the angles
            0x1a => {
                let (idx, k, slot) = self.f_196dc8_args16(o);
                if idx < 0 {
                    let q = self.w3b_optr(o, k);
                    self.f_121ac4(sp + 0x70, q + 0x10);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        let q = self.w3b_optr(o, k);
                        self.ram.copy(p + 0x70, q + 0x10, 12);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp + 0x70, 16);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    let q = self.w3b_optr(o, k);
                    self.ram.copy(p + 0x70, q + 0x10, 12);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    self.f_121ac4(a, q + 0x10);
                }
            }
            // the parts' +0x70 xyz set to the +0x10 vector of the owner's bone named by the effect's word k (0x19068c)
            0x1b => {
                let (idx, k, slot) = self.f_196dc8_args16(o);
                let own = self.ram.r32(o + 0xa4);
                let (m0, m1) = (self.ram.r32(own + 0x114), self.ram.r32(own + 0x110));
                let part = self.ram.r32(o.wrapping_add((k as u32).wrapping_mul(4)) + 0x50);
                let q = self.f_19068c(m0, m1, part);
                if idx < 0 {
                    self.f_121ac4(sp + 0x70, q + 0x10);
                    for i in self.w3b_targets(o, idx) {
                        let p = self.w3b_part(o, i, slot);
                        self.ram.copy(p + 0x70, q + 0x10, 12);
                        let a = self.w3b_angle(o, i, slot);
                        self.ram.copy(a, sp + 0x70, 16);
                    }
                } else {
                    let p = self.w3b_part(o, idx as u32, slot);
                    self.ram.copy(p + 0x70, q + 0x10, 12);
                    let a = self.w3b_angle(o, idx as u32, slot);
                    self.f_121ac4(a, q + 0x10);
                }
            }
            // the parts' +0x70 blended toward the effect's vector k by t: xyz = v t + p (1 - t), w = v's w
            0x1c => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri8(c) as i32;
                let slot = self.w3b_slot(o, self.ram.ri8(c + 1) as u32);
                let c = self.w3b_cmd(o);
                let k = self.ram.ri16(c + 2) as i32;
                let t = self.ram.rf32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                let src = Self::w3b_ovec(o, k);
                let u = 1.0 - t;
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_part(o, i, slot) + 0x70;
                    let v = self.ram.rv4(src);
                    let cur = self.ram.rv4(p);
                    let r: [f32; 4] = std::array::from_fn(|n| if n < 3 { v[n] * t + cur[n] * u } else { v[3] });
                    self.ram.wv4(p, r);
                }
            }
            _ => {}
        }
    }

    /// 0x196dc8's common arguments (index word, slot and vector halfwords): (index, k, part slot), the command
    /// pointer moved past them.
    fn f_196dc8_args16(&mut self, o: u32) -> (i32, i32, u32) {
        let c = self.w3b_cmd(o);
        let idx = self.ram.ri32(c);
        let k = self.ram.ri16(c + 6) as i32;
        let slot = self.w3b_slot(o, self.ram.ri16(c + 4) as u32);
        self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
        (idx, k, slot)
    }

    // ---- 0x1990a8: the sprite particles' commands

    /// The effect object's particle record i (+0xe4, 0x80 bytes each).
    fn w3b_pt(&self, o: u32, i: u32) -> u32 {
        self.ram.r32(o + 0xe4).wrapping_add(i.wrapping_mul(0x80))
    }

    /// 0x1990a8: one command on the effect's sprite particles (the command word at +0xd0 picks it; most take the
    /// particle index (< 0: all particles) first): their draw settings, life, position (+0x60) and colour (+0x70)
    /// set, added to, randomised or taken from other objects and bones, the texture uploaded (0x10dfbc), and the
    /// particles drawn as billboards (0x117f38 unturned, 0x118688 turned, through the 2D library's state at
    /// 0x1f4d70), each draw counting the particle's life down. Always 0.
    pub(crate) fn f_1990a8(&mut self, a0: u32) -> u32 {
        let o = a0;
        let c = self.w3b_cmd(o);
        let op = self.ram.r32(c);
        self.w3b_set_cmd(o, c + 4);
        if op >= 0x1b {
            return 0;
        }
        let sp = frame_enter(&mut self.ram, 0x170);
        self.f_1990a8_op(o, op, sp);
        frame_leave(&mut self.ram, sp, 0x170);
        0
    }

    /// 0x1990a8's command 0's fields copied from the command words at a into the particle e (the command pointer
    /// moved along as the program does).
    fn f_1990a8_fields(&mut self, o: u32, e: u32, a: u32) {
        self.ram.w32(e, self.ram.r32(a));
        self.w3b_set_cmd(o, a + 4);
        self.ram.w32(e + 4, self.ram.r32(a + 4));
        self.w3b_set_cmd(o, a + 8);
        for (k, src) in [(8u32, 8u32), (0xc, 0xa), (0x10, 0xc), (0x14, 0xe)] {
            self.ram.wi32(e + k, self.ram.ri16(a + src) as i32);
            self.w3b_set_cmd(o, a + src + 2);
        }
        for (k, src) in [(0x18u32, 0x10u32), (0x1c, 0x14), (0x20, 0x18)] {
            self.ram.w32(e + k, self.ram.r32(a + src));
            self.w3b_set_cmd(o, a + src + 4);
        }
        self.ram.w32(e + 0x24, self.ram.r32(a + 0x1c));
        self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
    }

    /// A random turn 0..0xffec (rand's low 15 bits scaled by 0xffed / 0x8000).
    fn f_1990a8_turn(&mut self) -> i32 {
        let r = self.f_1ebc38();
        div15(((r & 0x7fff).wrapping_mul(0xffed)) as i32)
    }

    fn f_1990a8_op(&mut self, o: u32, op: u32, sp: u32) {
        match op {
            // a particle's settings (all: the first set, then copied to the next ones), a random turn for -1
            0 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let a = c + 4;
                self.w3b_set_cmd(o, a);
                if idx < 0 {
                    let e0 = self.w3b_pt(o, 0);
                    self.f_1990a8_fields(o, e0, a);
                    let mut random = false;
                    if self.ram.ri32(self.w3b_pt(o, 0) + 0x18) == -1 {
                        random = true;
                        let t = self.f_1990a8_turn();
                        self.ram.wi32(self.w3b_pt(o, 0) + 0x18, t);
                    }
                    let mut i = 1;
                    while i < self.w3b_count(o) {
                        for k in [0u32, 4, 8, 0xc, 0x10, 0x14] {
                            let e = self.w3b_pt(o, i as u32);
                            self.ram.w32(e + k, self.ram.r32(e - 0x80 + k));
                        }
                        if random {
                            let t = self.f_1990a8_turn();
                            self.ram.wi32(self.w3b_pt(o, i as u32) + 0x18, t);
                        } else {
                            let e = self.w3b_pt(o, i as u32);
                            self.ram.w32(e + 0x18, self.ram.r32(e - 0x68));
                        }
                        for k in [0x1cu32, 0x20, 0x24] {
                            let e = self.w3b_pt(o, i as u32);
                            self.ram.w32(e + k, self.ram.r32(e - 0x80 + k));
                        }
                        i += 1;
                    }
                } else {
                    let e = self.w3b_pt(o, idx as u32);
                    self.f_1990a8_fields(o, e, a);
                    if self.ram.ri32(self.w3b_pt(o, idx as u32) + 0x18) == -1 {
                        let t = self.f_1990a8_turn();
                        self.ram.wi32(self.w3b_pt(o, idx as u32) + 0x18, t);
                    }
                }
            }
            // the life (+0x1c) set
            1 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let v = self.ram.r32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    self.ram.w32(e + 0x1c, v);
                }
            }
            // a random life lo..hi
            2 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let lo = self.ram.ri16(c + 4) as i32;
                let hi = self.ram.ri16(c + 6) as i32;
                self.w3b_set_cmd(o, c + 8);
                for i in self.w3b_targets(o, idx) {
                    let r = self.f_1ebc38();
                    let v = lo.wrapping_add(div15(hi.wrapping_sub(lo).wrapping_mul((r & 0x7fff) as i32)));
                    let e = self.w3b_pt(o, i);
                    self.ram.wi32(e + 0x1c, v);
                }
            }
            // the position / colour set to the command's vector
            3 | 4 => {
                let off = if op == 3 { 0x60 } else { 0x70 };
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                self.w3b_set_cmd(o, c + 8);
                let src = self.w3b_cmd(o);
                if idx >= 0 {
                    self.w3b_set_cmd(o, src + 0x10);
                }
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    self.ram.copy(e + off, src, 16);
                }
                if idx < 0 {
                    self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
                }
            }
            // the position / colour set to the effect's vector k
            5 | 6 => {
                let off = if op == 5 { 0x60 } else { 0x70 };
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let k = self.ram.ri32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                let src = Self::w3b_ovec(o, k);
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    self.ram.copy(e + off, src, 16);
                }
            }
            // the command's vector added to the position
            7 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                self.w3b_set_cmd(o, c + 8);
                let src = self.w3b_cmd(o);
                if idx >= 0 {
                    self.w3b_set_cmd(o, src + 0x10);
                }
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_pt(o, i) + 0x60;
                    let v = vadd(self.ram.rv4(p), self.ram.rv4(src));
                    self.ram.wv4(p, v);
                }
                if idx < 0 {
                    self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
                }
            }
            // the effect's vector k (w 0) added to the position
            8 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let k = self.ram.ri32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                self.ram.copy(sp, Self::w3b_ovec(o, k), 16);
                self.ram.w32(sp + 0xc, 0);
                for i in self.w3b_targets(o, idx) {
                    let p = self.w3b_pt(o, i) + 0x60;
                    let v = vadd(self.ram.rv4(p), self.ram.rv4(sp));
                    self.ram.wv4(p, v);
                }
            }
            // the position set to the +0x30 vector of the object at the effect's pointer k
            9 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let k = self.ram.ri32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                let src = self.w3b_optr(o, k) + 0x30;
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    self.ram.copy(e + 0x60, src, 16);
                }
            }
            // the position set to the midpoint of the objects at pointers a and b (their +0x30)
            0xa => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let ka = self.ram.ri16(c + 4) as i32;
                let kb = self.ram.ri16(c + 6) as i32;
                self.w3b_set_cmd(o, c + 8);
                let m = sp + 0x10;
                let pa = self.w3b_optr(o, ka) + 0x30;
                self.ram.copy(m, pa, 16);
                let pb = self.w3b_optr(o, kb) + 0x30;
                let v = vadd(self.ram.rv4(m), self.ram.rv4(pb));
                self.ram.wv4(m, v);
                let v = vscale(self.ram.rv4(m), ps2_div(1.0, 2.0));
                self.ram.wv4(m, v);
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    self.ram.copy(e + 0x60, m, 16);
                }
            }
            // the texture uploaded (bilinear filtering on): the effect's .ti (+0xd8's +0x24) image of particle n's
            // slot, or the .ti of the object at pointer k (its +0x24) image n
            0xb | 0xc => {
                self.f_11320c(1);
                let c = self.w3b_cmd(o);
                let (ti, n) = if op == 0xb {
                    let ti = self.ram.r32(self.ram.r32(o + 0xd8) + 0x24);
                    let e = self.w3b_pt(o, self.ram.r32(c));
                    (ti, self.ram.r32(e + 4))
                } else {
                    let q = self.w3b_optr(o, self.ram.ri32(c));
                    (self.ram.r32(q + 0x24), self.ram.r32(c + 4))
                };
                self.f_10dfbc(ti, n);
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
            }
            // the particles drawn (0xd unturned, 0xe turned billboards), their lives counted down
            0xd | 0xe => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                self.w3b_set_cmd(o, c + 8);
                self.f_1990a8_draw(o, idx, op == 0xe, sp);
            }
            // a random point on a ring (radius lo..hi at the angle of the command vector's x) turned by the matrix
            // at 0x1f4550 and placed at the object at pointer k (its +0x30)
            0xf => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let k = self.ram.ri32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                self.ram.copy(sp + 0x20, c + 8, 16);
                self.w3b_set_cmd(o, c + 0x18);
                let (scale, v) = if idx < 0 { (0x0020_c268u32, sp + 0x70) } else { (0x0020_c26cu32, sp + 0x20) };
                for i in self.w3b_targets(o, idx) {
                    self.f_1ebc38();
                    let ang = (self.ram.rf32(sp + 0x20) * self.ram.rf32(scale)) as i32;
                    let r = self.w3b_rand();
                    let lo = self.ram.rf32(sp + 0x28);
                    let rad = (self.ram.rf32(sp + 0x2c) - lo) * r * K31 + lo;
                    let n = (ang.wrapping_add(2) >> 2) as u32;
                    let tab = self.ram.r32(0x0020_c4d4);
                    let cs = self.ram.rf32(tab.wrapping_add((n.wrapping_add(0x1000) & 0x3fff) << 2));
                    self.ram.wf32(v, rad * cs);
                    let sn = self.ram.rf32(tab.wrapping_add((n & 0x3fff) << 2));
                    self.ram.wf32(v + 4, rad * sn);
                    self.ram.w32(v + 8, 0);
                    self.ram.wf32(v + 0xc, 1.0);
                    // the matrix transposed (PEXTLW / PEXTUW / PCPYLD / PCPYUD) into sp+0x30
                    let m: [[f32; 4]; 4] = std::array::from_fn(|r| self.ram.rv4(0x001f_4550 + 0x10 * r as u32));
                    for col in 0..4 {
                        let t: [f32; 4] = std::array::from_fn(|r| m[r][col]);
                        self.ram.wv4(sp + 0x30 + 0x10 * col as u32, t);
                    }
                    let w = vcombine(self.ram.rv4(sp + 0x30), self.ram.rv4(sp + 0x40), self.ram.rv4(sp + 0x50), self.ram.rv4(v));
                    self.ram.wv4(v, w);
                    let p = self.w3b_pt(o, i) + 0x60;
                    let q = self.w3b_optr(o, k) + 0x30;
                    let s = vadd(self.ram.rv4(q), self.ram.rv4(v));
                    self.ram.wv4(p, s);
                }
            }
            // the effect's vector k set to the direction from the object at pointer a (its +0x30) to the particle
            0x10 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let ka = self.ram.ri16(c + 4) as i32;
                let k = self.ram.ri16(c + 6) as i32;
                self.w3b_set_cmd(o, c + 8);
                let dst = Self::w3b_ovec(o, k);
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    let q = self.w3b_optr(o, ka) + 0x30;
                    let d = vsub(self.ram.rv4(e + 0x60), self.ram.rv4(q));
                    self.ram.wv4(dst, d);
                    let n = vnorm(self.ram.rv4(dst));
                    self.ram.wv4(dst, n);
                }
            }
            // the sizes +8 / +0xc set or added to (one particle given: the program writes the first)
            0x11 | 0x12 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let a = self.ram.ri16(c + 4) as i32;
                let b = self.ram.ri16(c + 6) as i32;
                self.w3b_set_cmd(o, c + 8);
                let range = if idx < 0 { self.w3b_targets(o, idx) } else { 0..1 };
                for i in range {
                    for (k, v) in [(8u32, a), (0xc, b)] {
                        let e = self.w3b_pt(o, i) + k;
                        let v = if op == 0x12 { v.wrapping_add(self.ram.ri32(e)) } else { v };
                        self.ram.wi32(e, v);
                    }
                }
            }
            // the size (+0x20, +0x24) set to the command's pair
            0x13 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                self.w3b_set_cmd(o, c + 8);
                for i in self.w3b_targets(o, idx) {
                    let c = self.w3b_cmd(o);
                    let e = self.w3b_pt(o, i);
                    self.ram.w32(e + 0x20, self.ram.r32(c));
                    let c = self.w3b_cmd(o);
                    let e = self.w3b_pt(o, i);
                    self.ram.w32(e + 0x24, self.ram.r32(c + 4));
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the size set to the effect's vector k's x, y
            0x14 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let k = self.ram.ri32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                let src = Self::w3b_ovec(o, k);
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    self.ram.w32(e + 0x20, self.ram.r32(src));
                    let e = self.w3b_pt(o, i);
                    self.ram.w32(e + 0x24, self.ram.r32(src + 4));
                }
            }
            // a random square size lo..hi
            0x15 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let lo = self.ram.rf32(c + 8);
                let hi = self.ram.rf32(c + 0xc);
                self.w3b_set_cmd(o, c + 0x18);
                for i in self.w3b_targets(o, idx) {
                    let r = self.w3b_rand();
                    let e = self.w3b_pt(o, i);
                    let v = lo + (hi - lo) * r * K31;
                    self.ram.wf32(e + 0x24, v);
                    self.ram.wf32(e + 0x20, v);
                }
            }
            // a random step (direction random in the axes of the bits 1, 2, 4, length lo..hi) added to the position
            0x16 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let bits = self.ram.r32(c + 4);
                let lo = self.ram.rf32(c + 8);
                let hi = self.ram.rf32(c + 0xc);
                self.w3b_set_cmd(o, c + 0x18);
                let v = sp + 0x30;
                for i in self.w3b_targets(o, idx) {
                    self.ram.wv4(v, [0.0; 4]);
                    for (bit, k) in [(1u32, 0u32), (2, 4), (4, 8)] {
                        if bits & bit != 0 {
                            let r = self.w3b_rand();
                            self.ram.wf32(v + k, r * 512.0 * K31 + -256.0);
                        }
                    }
                    let n = vnorm(self.ram.rv4(v));
                    self.ram.wv4(v, n);
                    let r = self.w3b_rand();
                    let s = lo + (hi - lo) * r * K31;
                    let w = vscale(self.ram.rv4(v), s);
                    self.ram.wv4(v, w);
                    let p = self.w3b_pt(o, i) + 0x60;
                    let a = vadd(self.ram.rv4(p), self.ram.rv4(v));
                    self.ram.wv4(p, a);
                }
            }
            // the position set to the owner's bone (0x19068c) named by the command's word / the effect's word k
            0x17 | 0x18 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let w = self.ram.r32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                let own = self.ram.r32(o + 0xa4);
                let (m0, m1) = (self.ram.r32(own + 0x114), self.ram.r32(own + 0x110));
                let part = if op == 0x17 { w } else { self.ram.r32(o.wrapping_add(w.wrapping_mul(4)) + 0x50) };
                let q = self.f_19068c(m0, m1, part);
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    self.ram.copy(e + 0x60, q + 0x30, 16);
                }
            }
            // the position set to the object at pointer k (its +0x30), y then the owner's +0x15c
            0x19 => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let k = self.ram.ri32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    let q = self.w3b_optr(o, k) + 0x30;
                    self.ram.copy(e + 0x60, q, 16);
                    let e = self.w3b_pt(o, i);
                    let y = self.ram.r32(self.ram.r32(o + 0xa4) + 0x15c);
                    self.ram.w32(e + 0x64, y);
                }
            }
            // the position set to the command's vector in the frame of the matrix at pointer k (rows normalised,
            // the translation row added)
            0x1a => {
                let c = self.w3b_cmd(o);
                let idx = self.ram.ri32(c);
                let k = self.ram.ri32(c + 4);
                self.w3b_set_cmd(o, c + 8);
                let m = self.w3b_optr(o, k);
                self.ram.copy(sp + 0x80, m, 0x40);
                self.ram.copy(sp + 0x40, sp + 0xb0, 16);
                for r in [0x80u32, 0x90, 0xa0] {
                    let n = vnorm(self.ram.rv4(sp + r));
                    self.ram.wv4(sp + r, n);
                }
                let v = vcombine(self.ram.rv4(sp + 0x80), self.ram.rv4(sp + 0x90), self.ram.rv4(sp + 0xa0), self.ram.rv4(self.w3b_cmd(o)));
                self.ram.wv4(sp + 0x30, v);
                let t = vadd(self.ram.rv4(sp + 0x40), self.ram.rv4(sp + 0x30));
                self.ram.wv4(sp + 0x40, t);
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
                for i in self.w3b_targets(o, idx) {
                    let e = self.w3b_pt(o, i);
                    self.ram.copy(e + 0x60, sp + 0x40, 16);
                }
            }
            _ => {}
        }
    }

    /// 0x1990a8's commands 0xd / 0xe: the particles (all, or the one given) with life left drawn as billboards
    /// through the 2D library's state at 0x1f4d70 (+0xac the texture record: the effect's +0xd8 +0x2c table, 0x24
    /// bytes per slot; +0x78 the flags; +0x88..+0x94 the sizes; +0x18 / +0x1c the size; +0x20 + slot x 0x10 the
    /// position; +0x68 + slot x 4 the colour packed from +0x70 (VFTOI0); +0xa8 the turn when turned), Z from +0x68
    /// (0x1e7c38); the life (+0x1c) counted down unless the game is paused (0x1f4058).
    fn f_1990a8_draw(&mut self, o: u32, idx: i32, turned: bool, sp: u32) {
        const G: u32 = 0x001f_4d70;
        if idx < 0 {
            self.f_111738(0, 1, 0);
            let e0 = self.w3b_pt(o, 0);
            let tex = (self.ram.ri32(e0 + 4) as u32).wrapping_mul(0x24).wrapping_add(self.ram.r32(self.ram.r32(o + 0xd8) + 0x2c));
            self.ram.w32(G + 0xac, tex);
            for (g, k) in [(0x78u32, 0u32), (0x90, 0x10), (0x94, 0x14)] {
                let e0 = self.w3b_pt(o, 0);
                self.ram.w32(G + g, self.ram.r32(e0 + k));
            }
            let mut i = 0;
            while i < self.w3b_count(o) {
                let e = self.w3b_pt(o, i as u32);
                let life = self.ram.r32(e + 0x1c);
                if life != 0 {
                    if self.ram.ri16(0x001f_4058) == 0 {
                        self.ram.w32(e + 0x1c, life.wrapping_sub(1));
                    }
                    let e = self.w3b_pt(o, i as u32);
                    let slot = self.ram.r32(e + 4);
                    self.ram.copy(G + 0x20 + slot.wrapping_mul(0x10), e + 0x60, 16);
                    if turned {
                        self.ram.wf32(G + 0xa8, self.ram.ri32(e + 0x18) as f32);
                    }
                    for (g, k) in [(0x88u32, 8u32), (0x8c, 0xc), (0x18, 0x20), (0x1c, 0x24)] {
                        let e = self.w3b_pt(o, i as u32);
                        self.ram.w32(G + g, self.ram.r32(e + k));
                    }
                    self.f_1990a8_billboard(o, i as u32, turned, sp);
                }
                i += 1;
            }
        } else {
            let e = self.w3b_pt(o, idx as u32);
            let life = self.ram.r32(e + 0x1c);
            if life == 0 {
                return;
            }
            if self.ram.ri16(0x001f_4058) == 0 {
                self.ram.w32(e + 0x1c, life.wrapping_sub(1));
            }
            self.f_111738(0, 1, 0);
            let e = self.w3b_pt(o, idx as u32);
            let tex = (self.ram.ri32(e + 4) as u32).wrapping_mul(0x24).wrapping_add(self.ram.r32(self.ram.r32(o + 0xd8) + 0x2c));
            self.ram.w32(G + 0xac, tex);
            for (g, k) in [(0x78u32, 0u32), (0x88, 8), (0x8c, 0xc), (0x90, 0x10), (0x94, 0x14)] {
                let e = self.w3b_pt(o, idx as u32);
                self.ram.w32(G + g, self.ram.r32(e + k));
            }
            let e = self.w3b_pt(o, idx as u32);
            let slot = self.ram.r32(e + 4);
            self.ram.copy(G + 0x20 + slot.wrapping_mul(0x10), e + 0x60, 16);
            if turned {
                self.ram.wf32(G + 0xa8, self.ram.ri32(e + 0x18) as f32);
            }
            self.ram.w32(G + 0x18, self.ram.r32(e + 0x20));
            let e = self.w3b_pt(o, idx as u32);
            self.ram.w32(G + 0x1c, self.ram.r32(e + 0x24));
            self.f_1990a8_billboard(o, idx as u32, turned, sp);
        }
        self.f_11c2d8();
    }

    /// One particle's colour packed (VFTOI0 of +0x70: r | g << 8 | b << 16 | a << 24) into the 2D library's colour
    /// table and its billboard drawn at +0x60.
    fn f_1990a8_billboard(&mut self, o: u32, i: u32, turned: bool, sp: u32) {
        const G: u32 = 0x001f_4d70;
        let e = self.w3b_pt(o, i);
        let c = self.ram.rv4(e + 0x70);
        for (k, x) in c.iter().enumerate() {
            self.ram.wi32(sp + 0x20 + 4 * k as u32, *x as i32);
        }
        let e = self.w3b_pt(o, i);
        let slot = self.ram.r32(e + 4);
        let packed = self.ram.r32(sp + 0x24) << 8 | self.ram.r32(sp + 0x20) | self.ram.r32(sp + 0x28) << 16 | self.ram.r32(sp + 0x2c) << 24;
        self.ram.w32(G + 0x68 + (slot << 2), packed);
        let e = self.w3b_pt(o, i);
        let z = self.f_1e7c38(self.ram.rf32(e + 0x68));
        let flags = self.ram.r32(G + 0x78);
        let colour = self.ram.r32(G + 0x68 + (self.ram.r32(e + 4) << 2));
        let a0 = z << 32 | flags as u64;
        if turned {
            self.f_118688(a0, e + 0x60, 0, colour);
        } else {
            self.f_117f38(a0, e + 0x60, 0, colour);
        }
    }

    // ---- 0x19b078: the tweens' commands

    /// A tween record of `size` bytes taken from the effect's pool (+0xbc) and linked at the tail of its list (the
    /// node at +4: back to the record, the list head +0xe8, the previous tail; +0xf0 the tail), its type set.
    fn w3b_tween(&mut self, o: u32, size: u32, ty: u32) -> u32 {
        let rec = self.ram.r32(o + 0xbc);
        self.ram.w32(o + 0xbc, rec.wrapping_add(size));
        let node = rec + 4;
        let tail = self.ram.r32(o + 0xf0);
        self.ram.w32(tail + 4, node);
        self.ram.w32(rec + 4, rec);
        self.ram.w32(node + 4, o + 0xe8);
        self.ram.w32(node + 8, self.ram.r32(o + 0xf0));
        self.ram.w32(o + 0xf0, node);
        self.ram.w32(rec, ty);
        rec
    }

    /// The vector at v divided over n frames (times 1 / n, VDIV and VMULq.xyzw).
    fn w3b_per_frame(&mut self, v: u32, n: i32) {
        let q = ps2_div(1.0, n as f32);
        let r = vscale(self.ram.rv4(v), q);
        self.ram.wv4(v, r);
    }

    /// A type 0 tween (0x30 bytes: +0x10 the step, +0x20 the target, +0x24 the frames) for the target t.
    fn w3b_tween0(&mut self, o: u32, n: i32, t: u32) -> u32 {
        let rec = self.w3b_tween(o, 0x30, 0);
        self.ram.wi32(rec + 0x24, n);
        self.ram.w32(rec + 0x20, t);
        rec
    }

    /// A type 2 tween (0x40 bytes: +0x10 and +0x20 two vectors, +0x30 the instance model's +0xa0, +0x34 the
    /// frames) for instance i.
    fn w3b_tween2(&mut self, o: u32, n: i32, i: u32) -> u32 {
        let rec = self.w3b_tween(o, 0x40, 2);
        self.ram.wi32(rec + 0x34, n);
        let m = self.w3b_model(o, i);
        self.ram.w32(rec + 0x30, m + 0xa0);
        rec
    }

    /// 0x19b078: one command starting tweens on the effect's instances (the command word at +0xd0 picks it; most
    /// take the frames, the instance index (< 0: all instances) and a motion slot first): type 0 records stepping a
    /// part's vector (+0x50, +0x60, +0x70), angle or other vector toward a goal (the step: (goal - now) / frames,
    /// or given), type 2 records with two vectors (scaled directions, random ones), type 6 (a circling step), 8, 9
    /// and 10 with their fields. Always 0.
    pub(crate) fn f_19b078(&mut self, a0: u32) -> u32 {
        let o = a0;
        let c = self.w3b_cmd(o);
        let op = self.ram.r32(c);
        self.w3b_set_cmd(o, c + 4);
        if op >= 0x1b {
            return 0;
        }
        let sp = frame_enter(&mut self.ram, 0x1f0);
        self.f_19b078_op(o, op, sp);
        frame_leave(&mut self.ram, sp, 0x1f0);
        0
    }

    /// 0x19b078's usual arguments: (frames word, index halfword, slot halfword): (frames, index, part slot); the
    /// command pointer not moved.
    fn f_19b078_args(&mut self, o: u32) -> (i32, i32, u32) {
        let c = self.w3b_cmd(o);
        let n = self.ram.ri32(c);
        let idx = self.ram.ri16(c + 4) as i32;
        let slot = self.w3b_slot(o, self.ram.ri16(c + 6) as u32);
        (n, idx, slot)
    }

    /// 0x19b078's halfword arguments (frames, index, slot, vector k): (frames, index, part slot, k); the command
    /// pointer moved past them.
    fn f_19b078_args16(&mut self, o: u32) -> (i32, i32, u32, i32) {
        let c = self.w3b_cmd(o);
        let n = self.ram.ri16(c) as i32;
        let idx = self.ram.ri16(c + 2) as i32;
        let k = self.ram.ri16(c + 6) as i32;
        let slot = self.w3b_slot(o, self.ram.ri16(c + 4) as u32);
        self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
        (n, idx, slot, k)
    }

    /// A type 0 tween from the vector `now` toward the vector `goal` over n frames (target `t`): the step written
    /// as (goal - now) / n.
    fn w3b_tween_to(&mut self, o: u32, n: i32, t: u32, goal: u32, now: u32) {
        let rec = self.w3b_tween0(o, n, t);
        let d = vsub(self.ram.rv4(goal), self.ram.rv4(now));
        self.ram.wv4(rec + 0x10, d);
        self.w3b_per_frame(rec + 0x10, n);
    }

    /// The command's random component: (hi - lo) rand 2^-31 + lo.
    fn w3b_rand_in(&mut self, lo: f32, hi: f32) -> f32 {
        let r = self.w3b_rand();
        (hi - lo) * r * K31 + lo
    }

    /// The soft-double random component of 0x19b078's command 0x15: rand x 512.0 x 2^-31 - 256.0 in doubles.
    fn w3b_rand_d(&mut self) -> f32 {
        let r = self.f_1ebc38();
        let d = self.f_1e9ac8(r);
        let d = self.f_1e9550(d, 0x4080_0000_0000_0000);
        let d = self.f_1e9550(d, 0x3e00_0000_0000_0000);
        let d = self.f_1e9490(d, 0xc070_0000_0000_0000);
        self.f_1e9d20(d)
    }

    fn f_19b078_op(&mut self, o: u32, op: u32, sp: u32) {
        match op {
            // the other vector array (+0x10): step (goal - now) / n (all: one step from the first instance)
            0 => {
                let (n, idx, slot) = self.f_19b078_args(o);
                let src = self.w3b_cmd(o) + 8;
                self.w3b_set_cmd(o, src);
                if idx < 0 {
                    let d = vsub(self.ram.rv4(src), self.ram.rv4(self.w3b_vec10(o, 0, slot)));
                    self.ram.wv4(sp, d);
                    self.w3b_per_frame(sp, n);
                    for i in self.w3b_targets(o, idx) {
                        let t = self.w3b_vec10(o, i, slot);
                        let rec = self.w3b_tween0(o, n, t);
                        self.ram.copy(rec + 0x10, sp, 16);
                    }
                } else {
                    let t = self.w3b_vec10(o, idx as u32, slot);
                    let src = self.w3b_cmd(o);
                    self.w3b_tween_to(o, n, t, src, t);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the angles: step (goal - now) / n
            1 => {
                let (n, idx, slot) = self.f_19b078_args(o);
                let src = self.w3b_cmd(o) + 8;
                self.w3b_set_cmd(o, src);
                if idx < 0 {
                    self.ram.copy(sp + 0x10, src, 16);
                    for i in self.w3b_targets(o, idx) {
                        let t = self.w3b_angle(o, i, slot);
                        self.w3b_tween_to(o, n, t, sp + 0x10, t);
                    }
                } else {
                    let t = self.w3b_angle(o, idx as u32, slot);
                    let src = self.w3b_cmd(o);
                    self.w3b_tween_to(o, n, t, src, t);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the angles / the part's +0x70: step the command's vector / n (3: nothing for an unknown slot)
            2 | 3 => {
                let (n, idx, slot) = self.f_19b078_args(o);
                if op == 3 && (slot as i32) < 0 {
                    self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x18);
                    return;
                }
                let src = self.w3b_cmd(o) + 8;
                self.w3b_set_cmd(o, src);
                let target = |m: &Self, i: u32| if op == 2 { m.w3b_angle(o, i, slot) } else { m.w3b_part(o, i, slot) + 0x70 };
                if idx < 0 {
                    let buf = if op == 2 { sp + 0x20 } else { sp + 0x30 };
                    let q = ps2_div(1.0, n as f32);
                    let v = vscale(self.ram.rv4(src), q);
                    self.ram.wv4(buf, v);
                    for i in self.w3b_targets(o, idx) {
                        let t = target(self, i);
                        let rec = self.w3b_tween0(o, n, t);
                        self.ram.copy(rec + 0x10, buf, 16);
                    }
                } else {
                    let t = target(self, idx as u32);
                    let rec = self.w3b_tween0(o, n, t);
                    let q = ps2_div(1.0, n as f32);
                    let v = vscale(self.ram.rv4(self.w3b_cmd(o)), q);
                    self.ram.wv4(rec + 0x10, v);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the part's +0x70: the command's vector as the step
            4 => {
                let (n, idx, slot) = self.f_19b078_args(o);
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                for i in self.w3b_targets(o, idx) {
                    let t = self.w3b_part(o, i, slot) + 0x70;
                    let rec = self.w3b_tween0(o, n, t);
                    let src = self.w3b_cmd(o);
                    self.ram.copy(rec + 0x10, src, 16);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the part's +0x60 (5: nothing for an unknown slot) / +0x50 / +0x70: step (goal - now) / n
            5 | 6 | 0x1a => {
                let (n, idx, slot) = self.f_19b078_args(o);
                if op == 5 && (slot as i32) < 0 {
                    self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x18);
                    return;
                }
                let off = match op {
                    5 => 0x60,
                    6 => 0x50,
                    _ => 0x70,
                };
                let src = self.w3b_cmd(o) + 8;
                self.w3b_set_cmd(o, src);
                if idx < 0 {
                    for i in self.w3b_targets(o, idx) {
                        let t = self.w3b_part(o, i, slot) + off;
                        self.w3b_tween_to(o, n, t, src, t);
                    }
                } else {
                    let t = self.w3b_part(o, idx as u32, slot) + off;
                    let rec = self.w3b_tween0(o, n, t);
                    let src = self.w3b_cmd(o);
                    if op != 6 {
                        // (the goal copied into the step first, then the difference taken there)
                        self.ram.copy(rec + 0x10, src, 16);
                        let d = vsub(self.ram.rv4(rec + 0x10), self.ram.rv4(t));
                        self.ram.wv4(rec + 0x10, d);
                    } else {
                        let d = vsub(self.ram.rv4(src), self.ram.rv4(t));
                        self.ram.wv4(rec + 0x10, d);
                    }
                    self.w3b_per_frame(rec + 0x10, n);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the part's +0x60 toward the effect's vector k: step (goal - now) / n, now the +0x60 (7) or the +0x50
            // (8); 9: the angles
            7..=9 => {
                let (n, idx, slot, k) = self.f_19b078_args16(o);
                let goal = Self::w3b_ovec(o, k);
                for i in self.w3b_targets(o, idx) {
                    let (t, now) = match op {
                        7 => {
                            let p = self.w3b_part(o, i, slot);
                            (p + 0x60, p + 0x60)
                        }
                        8 => {
                            let p = self.w3b_part(o, i, slot);
                            (p + 0x60, p + 0x50)
                        }
                        _ => {
                            let a = self.w3b_angle(o, i, slot);
                            (a, a)
                        }
                    };
                    self.w3b_tween_to(o, n, t, goal, now);
                }
            }
            // the angles: the command's vector as the step
            0xa => {
                let (n, idx, slot) = self.f_19b078_args(o);
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 8);
                for i in self.w3b_targets(o, idx) {
                    let t = self.w3b_angle(o, i, slot);
                    let rec = self.w3b_tween0(o, n, t);
                    let src = self.w3b_cmd(o);
                    self.ram.copy(rec + 0x10, src, 16);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x10);
            }
            // the angles: the effect's vector k as the step
            0xb => {
                let (n, idx, slot, k) = self.f_19b078_args16(o);
                for i in self.w3b_targets(o, idx) {
                    let t = self.w3b_angle(o, i, slot);
                    let rec = self.w3b_tween0(o, n, t);
                    self.ram.copy(rec + 0x10, Self::w3b_ovec(o, k), 16);
                }
            }
            // the angles: a random step (x and z in the first range, y in the second), w 1
            0xc => {
                let (n, idx, slot) = self.f_19b078_args(o);
                let c = self.w3b_cmd(o);
                self.w3b_set_cmd(o, c + 8);
                self.ram.copy(sp + 0x80, c + 8, 16);
                self.w3b_set_cmd(o, c + 0x18);
                for i in self.w3b_targets(o, idx) {
                    let t = self.w3b_angle(o, i, slot);
                    let rec = self.w3b_tween0(o, n, t);
                    for (k, lo) in [(0x10u32, 0x80u32), (0x14, 0x88), (0x18, 0x80)] {
                        let (l, h) = (self.ram.rf32(sp + lo), self.ram.rf32(sp + lo + 4));
                        let v = self.w3b_rand_in(l, h);
                        self.ram.wf32(rec + k, v);
                    }
                    self.ram.wf32(rec + 0x1c, 1.0);
                }
            }
            // type 2: the effect's vector k scaled by a and by b
            0xd => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri32(c);
                let idx = self.ram.ri16(c + 4) as i32;
                let k = self.ram.ri16(c + 6) as i32;
                self.w3b_set_cmd(o, c + 8);
                self.ram.copy(sp + 0xb0, c + 8, 16);
                self.w3b_set_cmd(o, c + 0x18);
                let src = Self::w3b_ovec(o, k);
                if idx < 0 {
                    let v = vscale3(self.ram.rv4(src), self.ram.rf32(sp + 0xb0));
                    self.ram.wv4(sp + 0x90, v);
                    let v = vscale3(self.ram.rv4(src), self.ram.rf32(sp + 0xb4));
                    self.ram.wv4(sp + 0xa0, v);
                    self.ram.w32(sp + 0x9c, 0);
                    self.ram.w32(sp + 0xac, 0);
                    for i in self.w3b_targets(o, idx) {
                        let rec = self.w3b_tween2(o, n, i);
                        self.ram.copy(rec + 0x10, sp + 0x90, 16);
                        self.ram.copy(rec + 0x20, sp + 0xa0, 16);
                    }
                } else {
                    let rec = self.w3b_tween2(o, n, idx as u32);
                    let v = vscale3(self.ram.rv4(src), self.ram.rf32(sp + 0xb0));
                    self.ram.wv4(rec + 0x10, v);
                    let v = vscale3(self.ram.rv4(src), self.ram.rf32(sp + 0xb4));
                    self.ram.wv4(rec + 0x20, v);
                    self.ram.w32(rec + 0x1c, 0);
                    self.ram.w32(rec + 0x2c, 0);
                }
            }
            // type 2: the part's +0x70 direction scaled by a and by b
            0xe => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri32(c);
                let idx = self.ram.ri16(c + 4) as i32;
                let a = self.ram.rf32(c + 8);
                let b = self.ram.rf32(c + 0xc);
                let slot = self.w3b_slot(o, self.ram.ri16(c + 6) as u32);
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x18);
                for i in self.w3b_targets(o, idx) {
                    let rec = self.w3b_tween2(o, n, i);
                    let p = self.w3b_part(o, i, slot) + 0x70;
                    let d = vnorm(self.ram.rv4(p));
                    self.ram.wv4(sp + 0x90, d);
                    let v = vscale3(self.ram.rv4(sp + 0x90), a);
                    self.ram.wv4(rec + 0x10, v);
                    let v = vscale3(self.ram.rv4(sp + 0x90), b);
                    self.ram.wv4(rec + 0x20, v);
                    self.ram.w32(rec + 0x1c, 0);
                    self.ram.w32(rec + 0x2c, 0);
                }
            }
            // the part's +0x60 toward a random point of the box lo..hi: step (goal - now) / n
            0xf => {
                let (n, idx, slot) = self.f_19b078_args(o);
                let c = self.w3b_cmd(o);
                self.w3b_set_cmd(o, c + 8);
                self.ram.copy(sp + 0xa0, c + 8, 16);
                self.w3b_set_cmd(o, c + 0x18);
                self.ram.copy(sp + 0xc0, c + 0x18, 16);
                self.w3b_set_cmd(o, c + 0x28);
                for i in self.w3b_targets(o, idx) {
                    let t = self.w3b_part(o, i, slot) + 0x60;
                    let rec = self.w3b_tween0(o, n, t);
                    for k in [0u32, 4, 8] {
                        let (l, h) = (self.ram.rf32(sp + 0xa0 + k), self.ram.rf32(sp + 0xc0 + k));
                        let v = self.w3b_rand_in(l, h);
                        self.ram.wf32(sp + 0x90 + k, v);
                    }
                    self.ram.w32(sp + 0x9c, 0);
                    let t = self.w3b_part(o, i, slot) + 0x60;
                    let d = vsub(self.ram.rv4(sp + 0x90), self.ram.rv4(t));
                    self.ram.wv4(rec + 0x10, d);
                    self.w3b_per_frame(rec + 0x10, n);
                }
            }
            // the part's +0x70: the step (0, 0, 0, random lo..hi) (the twist grows)
            0x10 => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri32(c);
                let idx = self.ram.ri32(c + 4);
                let slot = self.w3b_slot(o, self.ram.r32(c + 8));
                self.ram.wf32(sp + 0xd8, 0.0);
                self.ram.wf32(sp + 0xd4, 0.0);
                self.ram.wf32(sp + 0xd0, 0.0);
                for i in self.w3b_targets(o, idx) {
                    let c = self.w3b_cmd(o);
                    let (l, h) = (self.ram.rf32(c + 0xc), self.ram.rf32(c + 0x10));
                    let v = self.w3b_rand_in(l, h);
                    self.ram.wf32(sp + 0xdc, v);
                    let t = self.w3b_part(o, i, slot) + 0x70;
                    let rec = self.w3b_tween0(o, n, t);
                    self.ram.copy(rec + 0x10, sp + 0xd0, 16);
                }
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x18);
            }
            // the part's +0x60 / +0x50: the command's vector as the step
            0x11 | 0x12 => {
                let off = if op == 0x11 { 0x60 } else { 0x50 };
                let (n, idx, slot) = self.f_19b078_args(o);
                let c = self.w3b_cmd(o);
                let src = c + 8;
                self.w3b_set_cmd(o, src);
                if idx < 0 {
                    self.w3b_set_cmd(o, c + 0x18);
                    for i in self.w3b_targets(o, idx) {
                        let t = self.w3b_part(o, i, slot) + off;
                        let rec = self.w3b_tween0(o, n, t);
                        self.ram.copy(rec + 0x10, src, 16);
                    }
                } else {
                    let t = self.w3b_part(o, idx as u32, slot) + off;
                    let rec = self.w3b_tween0(o, n, t);
                    let src = self.w3b_cmd(o);
                    self.w3b_set_cmd(o, src + 0x10);
                    self.ram.copy(rec + 0x10, src, 16);
                }
            }
            // the other vector array (+0x10) over random frames lo..hi: step (goal - now) / frames
            0x13 => {
                let r = self.f_1ebc38();
                let c = self.w3b_cmd(o);
                let lo = self.ram.ri16(c) as i32;
                let hi = self.ram.ri16(c + 2) as i32;
                let n = lo.wrapping_add(div15(hi.wrapping_sub(lo).wrapping_mul((r & 0x7fff) as i32)));
                let idx = self.ram.ri16(c + 4) as i32;
                let slot = self.w3b_slot(o, self.ram.ri16(c + 6) as u32);
                let c = self.w3b_cmd(o);
                let src = c + 8;
                self.w3b_set_cmd(o, src);
                if idx < 0 {
                    self.w3b_set_cmd(o, c + 0x18);
                    for i in self.w3b_targets(o, idx) {
                        let t = self.w3b_vec10(o, i, slot);
                        self.w3b_tween_to(o, n, t, src, t);
                    }
                } else {
                    let t = self.w3b_vec10(o, idx as u32, slot);
                    let rec = self.w3b_tween0(o, n, t);
                    let src = self.w3b_cmd(o);
                    self.w3b_set_cmd(o, src + 0x10);
                    self.ram.copy(rec + 0x10, src, 16);
                    let d = vsub(self.ram.rv4(rec + 0x10), self.ram.rv4(t));
                    self.ram.wv4(rec + 0x10, d);
                    self.w3b_per_frame(rec + 0x10, n);
                }
            }
            // type 6 (0x50 bytes): circling the effect's vector k (y 0): +0x10 the model's +0xa0, +0x30 the centre,
            // +0x40 the distance, +0x20 the sideways step (random speed lo..hi), +0x44 the frames
            0x14 => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri32(c);
                let idx = self.ram.ri16(c + 4) as i32;
                let k = self.ram.ri16(c + 6) as i32;
                let r = self.w3b_rand();
                let c = self.w3b_cmd(o);
                let lo = self.ram.rf32(c + 8);
                let speed = (self.ram.rf32(c + 0xc) - lo) * r * K31 + lo;
                self.w3b_set_cmd(o, c + 0x18);
                for i in self.w3b_targets(o, idx) {
                    let rec = self.w3b_tween(o, 0x50, 6);
                    self.ram.wi32(rec + 0x44, n);
                    let m = self.w3b_model(o, i);
                    self.ram.w32(rec + 0x10, m + 0xa0);
                    let m = self.w3b_model(o, i);
                    self.ram.copy(sp + 0xe0, m + 0xa0, 16);
                    self.ram.copy(sp + 0xf0, Self::w3b_ovec(o, k), 16);
                    for z in [0xfcu32, 0xf4, 0xec, 0xe4] {
                        self.ram.wf32(sp + z, 0.0);
                    }
                    self.ram.copy(rec + 0x30, sp + 0xf0, 16);
                    let d = vsub(self.ram.rv4(sp + 0xf0), self.ram.rv4(sp + 0xe0));
                    self.ram.wv4(sp + 0xe0, d);
                    let len = vsq(self.ram.rv4(sp + 0xe0)).sqrt();
                    self.ram.wf32(rec + 0x40, len);
                    let side = if idx < 0 { sp + 0xf0 } else { rec + 0x20 };
                    self.ram.w32(side, self.ram.r32(sp + 0xe8));
                    self.ram.w32(side + 4, 0);
                    self.ram.wf32(side + 8, -self.ram.rf32(sp + 0xe0));
                    self.ram.w32(side + 0xc, 0);
                    let v = vnorm(self.ram.rv4(side));
                    self.ram.wv4(side, v);
                    let v = vscale3(self.ram.rv4(side), speed);
                    self.ram.wv4(rec + 0x20, v);
                }
            }
            // type 2: a random direction (doubles) scaled by a random lo..hi and by b
            0x15 => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri32(c);
                let idx = self.ram.ri32(c + 4);
                let lo = self.ram.rf32(c + 8);
                let hi = self.ram.rf32(c + 0xc);
                let b = self.ram.rf32(c + 0x10);
                self.w3b_set_cmd(o, c + 0x18);
                for i in self.w3b_targets(o, idx) {
                    let rec = self.w3b_tween2(o, n, i);
                    for k in [0u32, 4, 8] {
                        let v = self.w3b_rand_d();
                        self.ram.wf32(sp + 0xe0 + k, v);
                    }
                    self.ram.w32(sp + 0xec, 0);
                    let d = vnorm(self.ram.rv4(sp + 0xe0));
                    self.ram.wv4(sp + 0xe0, d);
                    let r = self.w3b_rand();
                    let s = lo + (hi - lo) * r * K31;
                    let v = vscale3(self.ram.rv4(sp + 0xe0), s);
                    self.ram.wv4(rec + 0x10, v);
                    let v = vscale3(self.ram.rv4(sp + 0xe0), b);
                    self.ram.wv4(rec + 0x20, v);
                }
            }
            // type 2: the effect's vector k scaled by a random lo..hi and by b
            0x16 => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri32(c);
                let idx = self.ram.ri16(c + 4) as i32;
                let k = self.ram.ri16(c + 6) as i32;
                let lo = self.ram.rf32(c + 8);
                let hi = self.ram.rf32(c + 0xc);
                let b = self.ram.rf32(c + 0x10);
                self.w3b_set_cmd(o, c + 0x18);
                let src = Self::w3b_ovec(o, k);
                for i in self.w3b_targets(o, idx) {
                    let rec = self.w3b_tween2(o, n, i);
                    let r = self.w3b_rand();
                    let s = lo + (hi - lo) * r * K31;
                    let v = vscale3(self.ram.rv4(src), s);
                    self.ram.wv4(rec + 0x10, v);
                    let v = vscale3(self.ram.rv4(src), b);
                    self.ram.wv4(rec + 0x20, v);
                    self.ram.wf32(rec + 0x2c, 0.0);
                    self.ram.wf32(rec + 0x1c, 0.0);
                }
            }
            // type 8 (0x50 bytes): on a bone record of the model's skeleton (+0x10), +0x20 zero, the command's
            // bytes and words, a random size (lo..hi times the two factors) at +0x38..+0x3e
            0x17 => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri16(c) as i32;
                let idx = self.ram.ri16(c + 2) as i32;
                let b5 = self.ram.ri8(c + 5) as i16 as u16;
                let b6 = self.ram.ri8(c + 6) as i16 as u16;
                let b7 = self.ram.ri8(c + 7) as i16 as u16;
                let w8 = self.ram.r32(c + 8);
                let wc = self.ram.r32(c + 0xc);
                let lo = self.ram.ri16(c + 0x10) as i32;
                let hi = self.ram.ri16(c + 0x12) as i32;
                let fy = self.ram.ri16(c + 0x14) as i32;
                let fz = self.ram.ri16(c + 0x16) as i32;
                let slot = self.w3b_slot(o, self.ram.ri8(c + 4) as u32);
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x18);
                for i in self.w3b_targets(o, idx) {
                    let rec = self.w3b_tween(o, 0x50, 8);
                    self.ram.wv4(rec + 0x20, [0.0; 4]);
                    self.ram.wi32(rec + 0x4c, n);
                    self.ram.w16(rec + 0x48, b5);
                    self.ram.w16(rec + 0x4a, b5);
                    self.ram.w16(rec + 0x40, b6);
                    self.ram.w16(rec + 0x42, b7);
                    self.ram.w16(rec + 0x44, b6);
                    self.ram.w16(rec + 0x46, b7);
                    let m = self.w3b_model(o, i);
                    let bones = self.ram.r32(self.ram.r32(self.ram.r32(m + 0x10) + 0x1c) + 8);
                    self.ram.w32(rec + 0x10, (slot << 7).wrapping_add(bones));
                    self.ram.w32(rec + 0x30, w8);
                    self.ram.w32(rec + 0x34, wc);
                    let r = self.f_1ebc38();
                    let v = lo.wrapping_add(div15(hi.wrapping_sub(lo).wrapping_mul((r & 0x7fff) as i32)));
                    let y = v.wrapping_mul(fy) as u16;
                    let z = v.wrapping_mul(fz) as u16;
                    self.ram.w16(rec + 0x38, y);
                    self.ram.w16(rec + 0x3a, z);
                    self.ram.w16(rec + 0x3c, y);
                    self.ram.w16(rec + 0x3e, z);
                }
            }
            // type 9 (0x30 bytes): +0x10 the part's +0x70, +0x14 the model's +0xa0, +0x18 the effect's pointer k,
            // +0x1c the command's halfword (< 0: the effect's halfword m), +0x20 the command's word
            0x18 => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri16(c) as i32;
                let idx = self.ram.ri16(c + 2) as i32;
                let k = self.ram.ri16(c + 6) as i32;
                let mut h = self.ram.ri16(c + 8) as i32;
                let m = self.ram.ri16(c + 0xa) as i32;
                let w = self.ram.r32(c + 0xc);
                let slot = self.w3b_slot(o, self.ram.ri16(c + 4) as u32) as i16 as i32 as u32;
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x18);
                let q = self.w3b_optr(o, k);
                if h < 0 {
                    h = self.ram.ri16(o.wrapping_add((m as u32).wrapping_mul(4)) + 0x50) as i32;
                }
                let (mut i, end) = if idx < 0 { (0i32, self.ram.ri16(o + 0xdc) as i32) } else { (idx, (idx + 1) as i16 as i32) };
                while i < end {
                    let rec = self.w3b_tween(o, 0x30, 9);
                    self.ram.wi32(rec + 0x24, n);
                    let p = self.w3b_part(o, i as u32, slot);
                    self.ram.w32(rec + 0x10, p + 0x70);
                    let md = self.w3b_model(o, i as u32);
                    self.ram.w32(rec + 0x14, md + 0xa0);
                    self.ram.w32(rec + 0x18, q);
                    self.ram.wi32(rec + 0x1c, h);
                    i = (i + 1) as i16 as i32;
                    self.ram.w32(rec + 0x20, w);
                }
            }
            // type 10 (0x30 bytes): +0x10 / +0x14 the command's words, +0x18 the model's +0xa0, +0x1c the part's
            // +0x70, +0x20 the frames
            0x19 => {
                let c = self.w3b_cmd(o);
                let n = self.ram.ri32(c);
                let idx = self.ram.ri16(c + 4) as i32;
                let a = self.ram.r32(c + 8);
                let b = self.ram.r32(c + 0xc);
                let slot = self.w3b_slot(o, self.ram.ri16(c + 6) as u32);
                self.w3b_set_cmd(o, self.w3b_cmd(o) + 0x18);
                for i in self.w3b_targets(o, idx) {
                    let rec = self.w3b_tween(o, 0x30, 10);
                    self.ram.wi32(rec + 0x20, n);
                    let md = self.w3b_model(o, i);
                    self.ram.w32(rec + 0x18, md + 0xa0);
                    let p = self.w3b_part(o, i, slot);
                    self.ram.w32(rec + 0x1c, p + 0x70);
                    self.ram.w32(rec + 0x10, a);
                    self.ram.w32(rec + 0x14, b);
                }
            }
            _ => {}
        }
    }

    // ---- callees

    /// 0x1904bc: the 4x4 basis at a1 from the direction at a0: rows u, v, w, (0, 0, 0, 1) with v = a0 normalised,
    /// u = up x v normalised (up the y axis, or the x axis when |v.y| is above the double at 0x205c18), w = u x v
    /// normalised (the identity is written first, then the three rows over it). The program gives a1 back.
    pub(crate) fn f_1904bc(&mut self, a0: u32, a1: u32) {
        let sp = frame_enter(&mut self.ram, 0x60);
        let v = vnorm(self.ram.rv4(a0));
        self.ram.wv4(sp, v);
        let mut d = self.f_1ea918(self.ram.rf32(sp + 4));
        if (self.f_1e9a78(d, 0) as i32) < 0 {
            d = self.f_1e94e8(0, d);
        }
        let thr = self.ram.r64(0x0020_5c18);
        if (self.f_1e9a78(d, thr) as i32) <= 0 {
            self.ram.w32(sp + 0x10, 0);
            self.ram.wf32(sp + 0x14, 1.0);
        } else {
            self.ram.wf32(sp + 0x10, 1.0);
            self.ram.w32(sp + 0x14, 0);
        }
        self.ram.w32(sp + 0x18, 0);
        self.ram.wf32(sp + 0x1c, 1.0);
        let cross = |a: [f32; 4], b: [f32; 4]| -> [f32; 4] { [a[1] * b[2] - b[1] * a[2], a[2] * b[0] - b[2] * a[0], a[0] * b[1] - b[0] * a[1], 0.0] };
        let u = cross(self.ram.rv4(sp + 0x10), self.ram.rv4(sp));
        self.ram.wv4(sp + 0x10, u);
        let u = vnorm(self.ram.rv4(sp + 0x10));
        self.ram.wv4(sp + 0x10, u);
        let w = cross(self.ram.rv4(sp + 0x10), self.ram.rv4(sp));
        self.ram.wv4(sp + 0x20, w);
        let w = vnorm(self.ram.rv4(sp + 0x20));
        self.ram.wv4(sp + 0x20, w);
        self.ram.wv4(a1 + 0x30, [0.0, 0.0, 0.0, 1.0]);
        self.ram.wv4(a1 + 0x20, [0.0, 0.0, 1.0, 0.0]);
        self.ram.wv4(a1 + 0x10, [0.0, 1.0, 0.0, 0.0]);
        self.ram.wv4(a1, [1.0, 0.0, 0.0, 0.0]);
        self.ram.copy(a1, sp + 0x10, 16);
        self.ram.copy(a1 + 0x10, sp, 16);
        self.ram.copy(a1 + 0x20, sp + 0x20, 16);
        frame_leave(&mut self.ram, sp, 0x60);
    }
}
