//! The PS2 game's code ported by address (engine addition, `prog`): functions the second porting wave needed.
//!
//! Groups:
//! - 0x184630: the extra bones' dynamics script (an interpreter of 16-byte ops at the bone record's +0x3c: byte 0
//!   the op, half-word 2 the part index through the model's map, then the op's operands), with its helpers (the
//!   VU0 library's add / subtract / apply, vector and matrix moves, angle forms 0x121ac4 / 0x17b110 / 0x17b3e8).
//! - 0x18b030 / 0x18d0f8: the extra bones' chain steps.
//! - 0x10cda0: a model part's vertex updates (cloth, hair) in its RAM data.
//! - 0x112454 / 0x11c0fc / 0x11dce4: the display mode's changes; 0x11a4dc / 0x119bf0 / 0x1c9720 / 0x1d5c08: the
//!   sound banks' file I/O and the monitor's channel (no IOP: the game state they change is kept, success
//!   reported); 0x170688: a model object drawn.
//!
//! State: none (the game's memory)

#![allow(clippy::too_many_arguments, clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return)]
// the VU0 ops kept as the program does them (VMAX / VMINI, a multiply by -1)
#![allow(clippy::neg_multiply, clippy::manual_clamp)]

use super::super::ram::Ram;
#[allow(unused_imports)]
use super::super::Machine;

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

/// The program's sine table pointer (gp - 0x7a1c): 0x4000 floats a turn.
const SINE_TABLE: u32 = 0x0020_c4d4;

/// The small-data float at gp - `off`.
fn gpf(ram: &Ram, off: u32) -> f32 {
    ram.rf32(0x0021_3ef0 - off)
}

/// The VU's division (VDIV): a zero divisor gives the largest float with the quotient's sign.
fn vu_div(n: f32, d: f32) -> f32 {
    if d == 0.0 {
        if n.is_sign_negative() != d.is_sign_negative() {
            -f32::MAX
        } else {
            f32::MAX
        }
    } else {
        n / d
    }
}

/// A double from the program's constant data.
fn dconst(ram: &Ram, a: u32) -> f64 {
    f64::from_bits(ram.r64(a))
}

/// 0x184630's registers that live across its ops: the frame (`sp`, 0x120 bytes in RAM: +0x20..+0x2c the
/// arguments a0..a3, +0x30 the model's part map, +0x34 the bone records, +0x38 the parts, +0x3c the flags of the
/// values computed for the current part index, +0x40 that index), the saved registers (s3 the op pointer, s4 the
/// bone record, s7 the part) and the saved float registers, as the program leaves them from op to op.
pub(crate) struct B46 {
    pub sp: u32,
    pub s0: u32,
    pub s1: u32,
    pub s2: u32,
    pub s3: u32,
    pub s4: u32,
    pub s5: u32,
    pub s6: u32,
    pub s7: u32,
    pub fp: u32,
    pub f20: f32,
    pub f21: f32,
    pub f22: f32,
    pub f23: f32,
    pub f24: f32,
    pub f25: f32,
}

impl Machine {
    // ---- the extra bones' dynamics script (0x184630)

    /// 0x184630: the extra bone a3 of object a0 (a1 its matrices, a2 the frame's data) stepped by its script (the
    /// bone record's +0x3c, ops of 16 bytes until an op that ends it). Before each op, for a new part index (op
    /// +2, through the model's map +0x28) the values its kind needs are computed once: kind 0x40 (bits 0xc0) the
    /// part's bend (f25 / f24 from its +0x70 / +0x78, folded past +-1 when +0x74 is negative), kind 0x80 its
    /// direction's angles (0x1f4070, 0x121ac4), kind 0xc0 the half-way direction to the rest vector 0x1f6fc0 and
    /// its matrix (0x1f4080 .. 0x1f40b0, 0x16ea48), the length along it (0x17b094). Ops 0x01..0xc3 (0x2053b0's
    /// table): see each `b46_op_..`; 0x23 skips; the others end the script.
    pub(crate) fn f_184630(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let sp = frame_enter(&mut self.ram, 0x120);
        self.ram.w32(sp + 0x20, a0);
        self.ram.w32(sp + 0x24, a1);
        self.ram.w32(sp + 0x28, a2);
        self.ram.w32(sp + 0x2c, a3);
        let map = self.ram.r32(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c) + 0x28);
        self.ram.w32(sp + 0x30, map);
        let recs = self.ram.r32(a0 + 0x18);
        self.ram.w32(sp + 0x34, recs);
        let s4 = recs.wrapping_add(a3.wrapping_mul(0x70));
        let parts = self.ram.r32(a0 + 0x14);
        self.ram.w32(sp + 0x38, parts);
        let s7 = parts.wrapping_add(a3.wrapping_mul(0xb0));
        let s3 = self.ram.r32(s4 + 0x3c);
        self.ram.w32(sp + 0x3c, 0);
        self.ram.w32(sp + 0x40, u32::MAX);
        let mut st = B46 { sp, s0: 0, s1: 0, s2: 0, s3, s4, s5: 0, s6: 0, s7, fp: 0, f20: 0.0, f21: 0.0, f22: 0.0, f23: 0.0, f24: 0.0, f25: 0.0 };
        loop {
            self.b46_head(&mut st);
            let op = self.ram.r8(st.s3);
            if !self.b46_op(op, &mut st) {
                break;
            }
        }
        frame_leave(&mut self.ram, sp, 0x120);
    }

    /// The part (+0x38's records, 0xb0 bytes) of 0x184630's current op's index through the model's map (+0x30).
    pub(crate) fn b46_part(&self, st: &B46) -> u32 {
        let i = self.ram.ri16(st.s3 + 2) as i32 as u32;
        let m = self.ram.ri16(self.ram.r32(st.sp + 0x30).wrapping_add(i << 1)) as i32 as u32;
        self.ram.r32(st.sp + 0x38).wrapping_add(m.wrapping_mul(0xb0))
    }

    /// 0x1846d0..0x184998: the values of the op's kind computed once per part index (see 0x184630).
    fn b46_head(&mut self, st: &mut B46) {
        let sp = st.sp;
        let idx = self.ram.ri16(st.s3 + 2) as i32 as u32;
        if self.ram.r32(sp + 0x40) != idx {
            self.ram.w32(sp + 0x3c, 0);
            self.ram.w32(sp + 0x40, idx);
        }
        let b = self.ram.r8(st.s3);
        if b & 0xc0 == 0x40 && self.ram.r32(sp + 0x3c) & 1 == 0 {
            let p = self.b46_part(st);
            if self.ram.rf32(p + 0x74) < 0.0 {
                let x = self.ram.rf32(p + 0x70);
                st.f25 = if x < 0.0 { (-1.0 - x) + -1.0 } else { (1.0 - x) + 1.0 };
                let z = self.ram.rf32(p + 0x78);
                st.f24 = if z < 0.0 { (-1.0 - z) + -1.0 } else { (1.0 - z) + 1.0 };
            } else {
                st.f25 = self.ram.rf32(p + 0x70);
                st.f24 = self.ram.rf32(p + 0x78);
            }
            self.ram.w32(sp + 0x3c, self.ram.r32(sp + 0x3c) | 1);
        } else if b & 0x80 != 0 && self.ram.r32(sp + 0x3c) & 2 == 0 {
            let p = self.b46_part(st);
            self.f_121ac4(0x001f_4070, p + 0x70);
            self.ram.w32(sp + 0x3c, self.ram.r32(sp + 0x3c) | 2);
        }
        let b = self.ram.r8(st.s3);
        if b & 0xc0 == 0xc0 && self.ram.r32(sp + 0x3c) & 4 == 0 {
            let p = self.b46_part(st);
            let v = self.ram.rv4(p + 0x70);
            let r = self.ram.rv4(0x001f_6fc0);
            let h = [v[0] + r[0], v[1] + r[1], v[2] + r[2], v[3] + r[3]];
            self.ram.wv4(0x001f_4080, h.map(|c| c * 0.5));
            st.s0 = 0x001f_4080;
            self.f_16ea48(0x001f_40b0, 0x001f_4080);
            self.ram.w32(0x001f_4080, 0);
            let f0 = self.ram.rf32(0x001f_4070) * self.ram.rf32(st.s3 + 4);
            self.ram.wf32(0x001f_4084, f0);
            self.ram.w32(0x001f_4088, 0);
            self.ram.w32(0x001f_408c, 0);
            self.f_17b094(0x001f_4080, 0x001f_40b0, 0x001f_4080);
            self.ram.w32(sp + 0x3c, self.ram.r32(sp + 0x3c) | 4);
        }
    }

    /// 0x184630's op `op` (0x2053b0's table): false when it ends the script.
    fn b46_op(&mut self, op: u8, st: &mut B46) -> bool {
        match op {
            0x01 => self.b46_op_01(st),
            0x02 => self.b46_op_02(st),
            0x03 => self.b46_op_03(st),
            0x04 => self.b46_op_04(st),
            0x05 => self.b46_op_05(st),
            0x06 => self.b46_op_06(st),
            0x07 => self.b46_op_07(st),
            0x08 => self.b46_op_08(st),
            0x09 => self.b46_op_09(st),
            0x0a => self.b46_op_0a(st),
            0x0b => self.b46_op_0b(st),
            0x0c => self.b46_op_0c(st),
            0x0d => self.b46_op_0d(st),
            0x0e => self.b46_op_0e(st),
            0x0f => self.b46_op_0f(st),
            0x10 => self.b46_op_10(st),
            0x11 => self.b46_op_11(st),
            0x12 => self.b46_op_12(st),
            0x13 => self.b46_op_13(st),
            0x14 => self.b46_op_14(st),
            0x15 => self.b46_op_15(st),
            0x18 => self.b46_op_18(st),
            0x19 => self.b46_op_19(st),
            0x1a => self.b46_op_1a(st),
            0x20 => self.b46_op_20(st),
            0x21 => self.b46_op_21(st),
            0x22 => self.b46_op_22(st),
            0x23 => {
                st.s3 = st.s3.wrapping_add(0x10);
                true
            }
            0x30 => self.b46_op_30(st),
            0x31 => self.b46_op_31(st),
            0x40 => self.b46_op_40(st),
            0x41 => self.b46_op_41(st),
            0x42 => self.b46_op_42(st),
            0x80 => self.b46_op_80(st),
            0x81 => self.b46_op_81(st),
            0x82 => self.b46_op_82(st),
            0x83 => self.b46_op_83(st),
            0x84 => self.b46_op_84(st),
            0x85 => self.b46_op_85(st),
            0x90 => self.b46_op_90(st),
            0xc0 => self.b46_op_c0(st),
            0xc1 => self.b46_op_c1(st),
            0xc2 => self.b46_op_c2(st),
            0xc3 => self.b46_op_c3(st),
            _ => false,
        }
    }

    /// 0x1878c4 (a tail several ops share): the part's direction and twist (+0x70) from the angles at a1 + 0x20
    /// (0x121b64), the next op.
    pub(crate) fn b46_t1878c4(&mut self, st: &mut B46, a1: u32) -> bool {
        self.f_121b64(st.s7 + 0x70, a1.wrapping_add(0x20));
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x189f58 (a shared tail): the direction and twist at a0 from the angles at 0x1f4090 (0x121b64), the next op.
    /// 0x189f50 enters with a0 = the part's +0x70.
    pub(crate) fn b46_t189f58(&mut self, st: &mut B46, a0: u32) -> bool {
        self.f_121b64(a0, 0x001f_4090);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x18a030 (a shared tail): the double v0 made a float into the part's +0x54, the next op.
    pub(crate) fn b46_t18a030(&mut self, st: &mut B46, v0: u64) -> bool {
        let f0 = self.f_1e9d20(v0);
        st.s3 = st.s3.wrapping_add(0x10);
        self.ram.wf32(st.s7 + 0x54, f0);
        true
    }

    // ---- 0x184630's helpers

    /// 0x107370: the record a0's +0xc gets (f12, f13) at +0x10 / +0x14.
    pub(crate) fn f_107370(&mut self, a0: u32, f12: f32, f13: f32) {
        let v0 = self.ram.r32(a0 + 0xc);
        self.ram.wf32(v0 + 0x10, f12);
        self.ram.wf32(v0 + 0x14, f13);
    }

    /// 0x1218e0: a0 = the vector a1 scaled by gp - 0x7fa4 (degrees to the game's angle units) as integers (VFTOI0).
    pub(crate) fn f_1218e0(&mut self, a0: u32, a1: u32) {
        let k = gpf(&self.ram, 0x7fa4);
        let v = self.ram.rv4(a1);
        for (i, c) in v.iter().enumerate() {
            self.ram.wi32(a0 + 4 * i as u32, (c * k) as i32);
        }
    }

    /// 0x121910: a0 = the integer vector a1 as floats x 360 / 65536 (game angles to degrees).
    pub(crate) fn f_121910(&mut self, a0: u32, a1: u32) {
        let v: [f32; 4] = std::array::from_fn(|i| self.ram.ri32(a1 + 4 * i as u32) as f32);
        self.ram.wv4(a0, v.map(|c| c * 0.005_493_164));
    }

    /// 0x121ac4: a0 = the angles (degrees, 0x121910) of the direction a1: x its pitch (the direction of (horizontal
    /// length, y)), y its heading (the direction of (x, -z)), z a1's twist (+0xc x gp - 0x7fa0). The w of the stack
    /// vector the program converts is never written there: taken as 0.
    pub(crate) fn f_121ac4(&mut self, a0: u32, a1: u32) {
        let sp = frame_enter(&mut self.ram, 0x40);
        let x = self.ram.rf32(a1);
        let z = self.ram.rf32(a1 + 8);
        let v = self.f_120c5c(x, -z);
        self.ram.w32(sp + 4, v);
        let x = self.ram.rf32(a1);
        let z = self.ram.rf32(a1 + 8);
        let h = (x * x + z * z).sqrt();
        let v = self.f_120c5c(h, self.ram.rf32(a1 + 4));
        self.ram.w32(sp, v);
        let t = self.ram.rf32(a1 + 0xc) * gpf(&self.ram, 0x7fa0);
        self.ram.wi32(sp + 8, t as i32);
        self.ram.w32(sp + 0xc, 0);
        self.f_121910(a0, sp);
        frame_leave(&mut self.ram, sp, 0x40);
    }

    /// 0x17b110: as 0x121ac4 with the pitch the direction of (y, horizontal length) and no twist (the stack
    /// vector's z and w the program never writes: taken as 0).
    pub(crate) fn f_17b110(&mut self, a0: u32, a1: u32) {
        let sp = frame_enter(&mut self.ram, 0x40);
        let x = self.ram.rf32(a1);
        let z = self.ram.rf32(a1 + 8);
        let v = self.f_120c5c(x, -z);
        self.ram.w32(sp + 4, v);
        let x = self.ram.rf32(a1);
        let z = self.ram.rf32(a1 + 8);
        let h = (x * x + z * z).sqrt();
        let v = self.f_120c5c(self.ram.rf32(a1 + 4), h);
        self.ram.w32(sp, v);
        self.ram.w32(sp + 8, 0);
        self.ram.w32(sp + 0xc, 0);
        self.f_121910(a0, sp);
        frame_leave(&mut self.ram, sp, 0x40);
    }

    /// 0x17b3e8: a0 = the unit direction of the angles a1 (degrees: 0x1218e0 makes them game angles): (cos x sin
    /// y, cos x, -sin x cos y when |y| > 0x205000's constant, else cos y sin x); its w is not written.
    pub(crate) fn f_17b3e8(&mut self, a0: u32, a1: u32) {
        let sp = frame_enter(&mut self.ram, 0x50);
        self.f_1218e0(sp, a1);
        let t = self.ram.r32(SINE_TABLE);
        let ix = (self.ram.ri32(sp).wrapping_add(2)) >> 2;
        let f20 = self.ram.rf32(t.wrapping_add(((ix.wrapping_add(0x1000) as u32) & 0x3fff) << 2));
        let mut s0 = self.f_1ea918(self.ram.rf32(a1 + 4));
        if (self.f_1e9a78(s0, 0) as i32) < 0 {
            s0 = self.f_1e94e8(0, s0);
        }
        let big = self.f_1e9a78(s0, self.ram.r64(0x0020_5000)) as i32 > 0;
        self.ram.wf32(a0 + 4, f20);
        let iy = (self.ram.ri32(sp + 4).wrapping_add(2)) >> 2;
        let t = self.ram.r32(SINE_TABLE);
        let cy = self.ram.rf32(t.wrapping_add(((iy.wrapping_add(0x1000) as u32) & 0x3fff) << 2));
        let sx = self.ram.rf32(t.wrapping_add((self.ram.r32(sp).wrapping_add(2)) & 0xfffc));
        let f0 = if big { -sx * cy } else { cy * sx };
        self.ram.wf32(a0 + 8, f0);
        let sy = self.ram.rf32(t.wrapping_add(((iy as u32) & 0x3fff) << 2));
        self.ram.wf32(a0, f20 * sy);
        frame_leave(&mut self.ram, sp, 0x50);
    }

    /// 0x17b094: a0 = a2's xyz through the 3x4 rows at a1 (x row0 + y row1 + z row2, all four lanes).
    pub(crate) fn f_17b094(&mut self, a0: u32, a1: u32, a2: u32) {
        let (r0, r1, r2) = (self.ram.rv4(a1), self.ram.rv4(a1 + 0x10), self.ram.rv4(a1 + 0x20));
        let v = self.ram.rv4(a2);
        let o: [f32; 4] = std::array::from_fn(|c| (r0[c] * v[0] + r1[c] * v[1]) + r2[c] * v[2]);
        self.ram.wv4(a0, o);
    }

    /// 0x17b0b8: the three rows at a1 copied to a0.
    pub(crate) fn f_17b0b8(&mut self, a0: u32, a1: u32) {
        self.ram.copy(a0, a1, 0x30);
    }

    /// 0x17b0d8: a0 = a1 with its x and z clamped to [f12, f13] (VMAX then VMINI; y and w kept).
    pub(crate) fn f_17b0d8(&mut self, a0: u32, a1: u32, f12: f32, f13: f32) {
        let mut v = self.ram.rv4(a1);
        for i in [0, 2] {
            v[i] = v[i].max(f12).min(f13);
        }
        self.ram.wv4(a0, v);
    }

    /// 0x17b0fc: a0 = a1 + a2 in xyz (VADD.xyz). The w the program stores is the VU0 register's leftover: taken
    /// as a1's.
    pub(crate) fn f_17b0fc(&mut self, a0: u32, a1: u32, a2: u32) {
        let (a, b) = (self.ram.rv4(a1), self.ram.rv4(a2));
        self.ram.wv4(a0, [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3]]);
    }

    /// 0x17bd20: the three vectors at a1 copied to a0's +0x70, +0x50, +0x60.
    pub(crate) fn f_17bd20(&mut self, a0: u32, a1: u32) {
        self.ram.copy(a0 + 0x70, a1, 16);
        self.ram.copy(a0 + 0x50, a1 + 0x10, 16);
        self.ram.copy(a0 + 0x60, a1 + 0x20, 16);
    }

    /// 0x17bd88: *a0 += f13; 1 when f12 <= the sum.
    pub(crate) fn f_17bd88(&mut self, a0: u32, f12: f32, f13: f32) -> u32 {
        let s = f13 + self.ram.rf32(a0);
        self.ram.wf32(a0, s);
        (f12 <= s) as u32
    }

    /// 0x17bdb0: a0's +0x70, +0x50, +0x60 blended toward a1's three vectors: a1 x f12 + the vector x (1 - f12).
    pub(crate) fn f_17bdb0(&mut self, a0: u32, a1: u32, f12: f32) {
        let u = 1.0 - f12;
        for (o, k) in [(0x70u32, 0u32), (0x50, 0x10), (0x60, 0x20)] {
            let (a, c) = (self.ram.rv4(a1 + k), self.ram.rv4(a0 + o));
            let v: [f32; 4] = std::array::from_fn(|i| a[i] * f12 + c[i] * u);
            self.ram.wv4(a0 + o, v);
        }
    }

    /// 0x17be34: a0's +0x70, +0x50, +0x60 moved by 1 / f12 of the way to a1's three vectors.
    pub(crate) fn f_17be34(&mut self, a0: u32, a1: u32, f12: f32) {
        let k = super::ps2_div(1.0, f12);
        let pairs = [(0x70u32, 0u32), (0x50, 0x10), (0x60, 0x20)];
        let d: Vec<[f32; 4]> = pairs
            .iter()
            .map(|&(o, s)| {
                let (a, b) = (self.ram.rv4(a1 + s), self.ram.rv4(a0 + o));
                [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
            })
            .collect();
        for (i, &(o, _)) in pairs.iter().enumerate() {
            let c = self.ram.rv4(a0 + o);
            let v: [f32; 4] = std::array::from_fn(|j| c[j] + d[i][j] * k);
            self.ram.wv4(a0 + o, v);
        }
    }

    /// 0x18a384: the direction (degrees) of (a0's z, a0's y).
    pub(crate) fn f_18a384(&mut self, a0: u32) -> f32 {
        let v = self.f_120c5c(self.ram.rf32(a0 + 8), self.ram.rf32(a0 + 4));
        v as i32 as f32 * 0.005_493_164
    }

    /// 0x18a3c0: a0 = (0, cos, sin, 0) of the angle f12 (x gp - 0x7ce0 to game angles, the sine table).
    pub(crate) fn f_18a3c0(&mut self, a0: u32, f12: f32) {
        let a = (f12 * gpf(&self.ram, 0x7ce0)) as i32;
        let i = (a.wrapping_add(2) >> 2) as u32;
        let t = self.ram.r32(SINE_TABLE);
        let c = self.ram.rf32(t.wrapping_add((i.wrapping_add(0x1000) & 0x3fff) << 2));
        self.ram.wf32(a0 + 4, c);
        let s = self.ram.rf32(t.wrapping_add((i & 0x3fff) << 2));
        self.ram.wf32(a0 + 8, s);
        self.ram.wf32(a0 + 0xc, 0.0);
        self.ram.wf32(a0, 0.0);
    }

    /// 0x18a634: the extra bone of object a0 that the model's map gives the part a1 has the flags a2 cleared (+4).
    pub(crate) fn f_18a634(&mut self, a0: u32, a1: u32, a2: u32) {
        let recs = self.ram.r32(a0 + 0x18);
        let map = self.ram.r32(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c) + 0x28);
        let m = self.ram.ri16(map.wrapping_add(a1 << 1)) as i32 as u32;
        let r = m.wrapping_mul(0x70).wrapping_add(recs);
        self.ram.w32(r + 4, !a2 & self.ram.r32(r + 4));
    }

    /// 0x18a7d4: a0's +0x80 = the matrix a1's origin (+0x30).
    pub(crate) fn f_18a7d4(&mut self, a0: u32, a1: u32) {
        self.ram.copy(a0 + 0x80, a1 + 0x30, 16);
    }

    /// 0x16e968: the three rows at a1 scaled by a2's x, y, z into a0.
    pub(crate) fn f_16e968(&mut self, a0: u32, a1: u32, a2: u32) {
        for i in 0..3u32 {
            let k = self.ram.rf32(a2 + 4 * i);
            let v = self.ram.rv4(a1 + 0x10 * i);
            self.ram.wv4(a0 + 0x10 * i, v.map(|c| c * k));
        }
    }

    /// 0x1d7340: sceVu0ApplyMatrix: a0 = the vector a2 through the matrix a1 (x row0 + y row1 + z row2 + w row3).
    pub(crate) fn f_1d7340(&mut self, a0: u32, a1: u32, a2: u32) {
        let r: [[f32; 4]; 4] = std::array::from_fn(|i| self.ram.rv4(a1 + 0x10 * i as u32));
        let v = self.ram.rv4(a2);
        let o: [f32; 4] = std::array::from_fn(|c| ((r[0][c] * v[0] + r[1][c] * v[1]) + r[2][c] * v[2]) + r[3][c] * v[3]);
        self.ram.wv4(a0, o);
    }

    /// 0x1d7558: sceVu0AddVector: a0 = a1 + a2.
    pub(crate) fn f_1d7558(&mut self, a0: u32, a1: u32, a2: u32) {
        let (a, b) = (self.ram.rv4(a1), self.ram.rv4(a2));
        self.ram.wv4(a0, [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]);
    }

    /// 0x1d7570: sceVu0SubVector: a0 = a1 - a2.
    pub(crate) fn f_1d7570(&mut self, a0: u32, a1: u32, a2: u32) {
        let (a, b) = (self.ram.rv4(a1), self.ram.rv4(a2));
        self.ram.wv4(a0, [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]);
    }

    /// 0x1d75b8: sceVu0TransMatrix: a0 = the matrix a1 with its origin moved by a2's xyz (w kept).
    pub(crate) fn f_1d75b8(&mut self, a0: u32, a1: u32, a2: u32) {
        let v = self.ram.rv4(a2);
        let mut o = self.ram.rv4(a1 + 0x30);
        for i in 0..3 {
            o[i] += v[i];
        }
        self.ram.copy(a0, a1, 0x30);
        self.ram.wv4(a0 + 0x30, o);
    }

    /// 0x1d7e80: the three floats at a1 copied to a0.
    pub(crate) fn f_1d7e80(&mut self, a0: u32, a1: u32) {
        for k in [0u32, 4, 8] {
            self.ram.w32(a0 + k, self.ram.r32(a1 + k));
        }
    }

    // ---- group G1 (ops 0x01..0x0a): begin
    /// 0x184630 op 0x01 (0x1849c4): the part's twist (f23 = the mapped part's +0x7c x op +4, kept at +0x7c); when
    /// op +8 or op +0xc is not 0, the mapped part's direction angles (0x1f4090, 0x121ac4) get their pitch scaled by
    /// the mean of op +8 and op +0xc and the twist f23, made the part's direction (0x189f58).
    pub(crate) fn b46_op_01(&mut self, st: &mut B46) -> bool {
        let p = self.b46_part(st);
        st.f23 = self.ram.rf32(p + 0x7c) * self.ram.rf32(st.s3 + 4);
        self.ram.wf32(st.s7 + 0x7c, st.f23);
        if self.ram.rf32(st.s3 + 8) == 0.0 && self.ram.rf32(st.s3 + 0xc) == 0.0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let p = self.b46_part(st);
        st.s0 = 0x001f_0000;
        self.f_121ac4(0x001f_4090, p + 0x70);
        let f0 = (self.ram.rf32(st.s3 + 8) + self.ram.rf32(st.s3 + 0xc)) * 0.5;
        let f0 = f0 * self.ram.rf32(0x001f_4090);
        self.ram.wf32(0x001f_4090, f0);
        self.ram.wf32(0x001f_4098, st.f23);
        let a0 = st.s7 + 0x70;
        self.b46_t189f58(st, a0)
    }

    /// 0x184630 op 0x02 (0x184a98): the part's direction (+0x70) copied from the mapped part's.
    pub(crate) fn b46_op_02(&mut self, st: &mut B46) -> bool {
        let p = self.b46_part(st);
        self.ram.copy(st.s7 + 0x70, p + 0x70, 16);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x03 (0x184ad4): when the part is on (8), it looks toward the target (`b46_g1_aim`): the
    /// direction carried into the frame of the bone's matrix (a2's record a3, +0x10) and its parent's angles
    /// (halved pitch, twist 0.75 of +0x7c, 0x1f40a0 .. 0x1f4160), turned to angles (0x17b110), the twist f23
    /// half of minus the heading clamped to +-40, the pitch weakened past 40 degrees (f20 = 40 / |heading|) and
    /// x 0.75, back to a direction (0x17b3e8) scaled by f20 plus the parent's direction, normalized, with the
    /// twist f23; the part's direction moves a quarter of the way to it (0x1850d0).
    pub(crate) fn b46_op_03(&mut self, st: &mut B46) -> bool {
        if self.ram.r32(st.s7) & 8 == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        self.b46_g1_aim(st);
        let sp = st.sp;
        let a3 = self.ram.r32(sp + 0x2c);
        let a2 = self.ram.r32(sp + 0x28).wrapping_add(a3.wrapping_mul(0x90));
        let a1 = self.b46_g1_matrix(st);
        st.s0 = 0x001f_0000;
        self.f_1d7370(0x001f_4170, a1, a2 + 0x10, 0.0);
        self.f_1d7438(0x001f_4170, 0x001f_4170, 0, 0.0);
        self.ram.wv4(0x001f_41a0, [0.0, 0.0, 0.0, 1.0]);
        st.s1 = 0x001f_0000;
        self.f_1d7340(0x001f_40a0, 0x001f_4170, 0x001f_6fb0);
        st.s0 = 0x001f_4070;
        self.ram.w32(0x001f_40ac, 0);
        self.f_121ac4(0x001f_40a0, 0x001f_40a0);
        let f0 = self.ram.rf32(0x001f_40a0) * 0.5;
        self.ram.wf32(0x001f_40a0, f0);
        self.f_121b64(0x001f_40a0, 0x001f_40a0);
        let f0 = self.ram.rf32(st.s7 + 0x7c) * 0.75;
        self.ram.wf32(0x001f_40ac, f0);
        self.f_16ea48(0x001f_4130, 0x001f_40a0);
        let a1 = self.b46_g1_matrix(st);
        self.f_1d7370(0x001f_4130, a1, 0x001f_4130, 0.0);
        self.f_1d7438(0x001f_4130, 0x001f_4130, 0, 0.0);
        self.ram.wv4(0x001f_4160, [0.0, 0.0, 0.0, 1.0]);
        st.s0 = 0x001f_0000;
        self.f_1d7340(0x001f_4090, 0x001f_4130, 0x001f_4090);
        self.f_17b110(0x001f_4090, 0x001f_4090);
        let forty = f64::to_bits(40.0);
        let mut d = self.f_1ea918(self.ram.rf32(0x001f_4094));
        if (self.f_1e9a78(d, 0) as i32) < 0 {
            d = self.f_1e94e8(0, d);
        }
        if (self.f_1e9a78(d, forty) as i32) > 0 {
            let mut d = self.f_1ea918(self.ram.rf32(0x001f_4094));
            if (self.f_1e9a78(d, 0) as i32) < 0 {
                d = self.f_1e94e8(0, d);
            }
            // s0 holds the double here: its low word kept.
            st.s0 = d as u32;
            let q = self.f_1e97f8(forty, d);
            st.f20 = self.f_1e9d20(q);
        } else {
            st.s0 = d as u32;
            st.f20 = 1.0;
        }
        let f0 = self.ram.rf32(0x001f_4090) * 0.75;
        self.ram.wf32(0x001f_4090, f0);
        st.f23 = -self.ram.rf32(0x001f_4094) * 0.5;
        st.f23 = st.f23.clamp(-40.0, 40.0);
        st.s0 = 0x001f_4070;
        self.ram.w32(0x001f_4094, 0);
        self.f_17b3e8(0x001f_4090, 0x001f_4090);
        self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, st.f20);
        self.f_1d7558(0x001f_4090, 0x001f_40a0, 0x001f_4090);
        self.f_1d7400(0x001f_4090, 0x001f_4090, 0, 0.0);
        self.ram.wf32(0x001f_409c, st.f23);
        st.s1 = st.s7 + 0x70;
        let s1 = st.s1;
        self.f_1d7570(0x001f_4090, 0x001f_4090, s1);
        self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.25);
        self.b46_g1_t1850d0(st, s1, s1)
    }

    /// 0x184630 op 0x04 (0x184e54): when the bone's matrix (a1's a3) is above the ground (gp - 0x6918) - 13, the
    /// part's direction is pulled toward the ground: the bone's frame (the unit matrix with the record's +0x50 x
    /// 1.5 as origin 0x1f4120, through the bone's matrix; the record's +8 part's matrix through the record's
    /// +0x10 one, transposed), the matrix's origin to the ground point (y the ground - 13) made unit and carried
    /// into it, x 0, z not above 0; the part's direction moves a quarter of the remaining way, then its angles
    /// (0x121ac4) with the pitch kept under 85 made the direction again (0x189f50 / 0x189f54). Else, unless the
    /// part's +0x70 and +0x78 are both 0, it moves 0.375 of the way to the rest vector 0x1f6fb0 (0x1850d0).
    pub(crate) fn b46_op_04(&mut self, st: &mut B46) -> bool {
        let sp = st.sp;
        let a3 = self.ram.r32(sp + 0x2c);
        st.s5 = (a3 << 6).wrapping_add(self.ram.r32(sp + 0x24));
        let d = self.f_1ea918(self.ram.rf32(st.s5 + 0x34));
        st.s0 = d as u32;
        let g = self.f_1ea918(gpf(&self.ram, 0x6918));
        let lim = self.f_1e9490(g, f64::to_bits(-13.0));
        st.s2 = 0x001f_0000;
        if (self.f_1e9a78(d, lim) as i32) > 0 {
            self.f_1d7660(0x001f_40f0, 0, 0, 0, 0.0);
            st.s0 = 0x001f_4120;
            let r = self.ram.r32(sp + 0x28).wrapping_add(self.ram.r32(sp + 0x2c).wrapping_mul(0x90));
            let v = self.ram.rv4(r + 0x50);
            let mut o = self.ram.rv4(0x001f_4120);
            for i in 0..3 {
                o[i] = v[i] * 1.5;
            }
            self.ram.wv4(0x001f_4120, o);
            let s5 = st.s5;
            self.f_1d7370(0x001f_40f0, s5, 0x001f_40f0, 0.0);
            let s1 = self.ram.r32(sp + 0x28).wrapping_add(self.ram.r32(sp + 0x2c).wrapping_mul(0x90));
            st.s1 = s1;
            let a1 = self.ram.r32(sp + 0x24).wrapping_add(self.ram.r32(s1 + 8) << 6);
            self.f_1d7370(0x001f_4130, a1, s1 + 0x10, 0.0);
            st.s0 = 0x001f_4160;
            self.ram.wv4(0x001f_4160, [0.0, 0.0, 0.0, 1.0]);
            self.f_1d7438(0x001f_40b0, 0x001f_4130, 0, 0.0);
            st.s1 = 0x001f_4090;
            let a3 = self.ram.r32(sp + 0x2c);
            self.ram.copy(0x001f_4090, (a3 << 6).wrapping_add(self.ram.r32(sp + 0x24)) + 0x30, 16);
            st.s0 = 0x001f_4070;
            let g = self.f_1ea918(gpf(&self.ram, 0x6918));
            let y = self.f_1e9490(g, f64::to_bits(-13.0));
            let f0 = self.f_1e9d20(y);
            self.ram.wf32(0x001f_4124, f0);
            self.ram.wf32(0x001f_4094, f0);
            st.s0 = 0x001f_4120;
            let (a, b) = (self.ram.rv4(0x001f_4090), self.ram.rv4(0x001f_4120));
            self.ram.wv4(0x001f_4090, [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]);
            st.s0 = 0x001f_0000;
            self.f_1d7400(0x001f_4090, 0x001f_4090, 0, 0.0);
            self.f_1d7340(0x001f_4090, 0x001f_40b0, 0x001f_4090);
            self.ram.w32(0x001f_4090, 0);
            let f0 = self.ram.rf32(0x001f_4098);
            let f1 = self.ram.rf32(0x001f_4090);
            if f1 < f0 {
                self.ram.wf32(0x001f_4098, f1);
            }
            st.s1 = st.s7 + 0x70;
            let s1 = st.s1;
            self.f_1d7570(0x001f_4090, 0x001f_4090, s1);
            self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.75);
            self.f_1d7558(s1, s1, 0x001f_4090);
            self.f_121ac4(0x001f_4090, s1);
            if 85.0 < self.ram.rf32(0x001f_4090) {
                self.ram.wf32(0x001f_4090, 85.0);
            }
            let a0 = st.s7 + 0x70;
            return self.b46_t189f58(st, a0);
        }
        st.s0 = st.s7 + 0x70;
        if self.ram.rf32(st.s7 + 0x70) == 0.0 && self.ram.rf32(st.s7 + 0x78) == 0.0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        st.s1 = 0x001f_0000;
        let s0 = st.s0;
        self.f_1d7570(0x001f_4090, 0x001f_6fb0, s0);
        self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.375);
        self.b46_g1_t1850d0(st, s0, s0)
    }

    /// 0x184630 op 0x05 (0x1850e8): the bone's swing angle (+0x1c, the part's direction made from it by
    /// 0x18a3c0) while the part is on (8), the bone free (+4 0x10000), the bone op +0xc names free (+4 0x90000)
    /// and the debug flag 2 (gp - 0x6914) off: with the bone's flag 0x10000000 a timed swing (state +0x12: 0
    /// moving +0x1c toward +0x24 over the +8 frames then holding +0xa frames (+0x10), 1 holding then back to
    /// state 0 with +0xc frames and the flag cleared); without it, following the bone the map's entry 1 names:
    /// the part's direction toward its +0x38 record's +0x90 by op +8 (the angle then taken from it, 0x185568)
    /// or, with none, +0x1c x (1 - op +8). Otherwise the state is cleared and the angle taken from the direction
    /// (0x18a384).
    pub(crate) fn b46_op_05(&mut self, st: &mut B46) -> bool {
        if self.ram.r32(st.s7) & 8 == 0 {
            let v0 = self.ram.ri16(st.s4 + 0x12);
            return self.b46_g1_t185560(st, v0);
        }
        if self.ram.r32(st.s4 + 4) & 0x10000 != 0 {
            let v0 = self.ram.ri16(st.s4 + 0x12);
            return self.b46_g1_t185560(st, v0);
        }
        let i = self.ram.rf32(st.s3 + 0xc) as i32 as u32;
        let r = i.wrapping_mul(0x70).wrapping_add(self.ram.r32(st.sp + 0x34));
        if self.ram.r32(r + 4) & 0x90000 != 0 {
            let v0 = self.ram.ri16(st.s4 + 0x12);
            return self.b46_g1_t185560(st, v0);
        }
        if self.ram.r32(0x0020_d5dc) & 2 != 0 {
            let v0 = self.ram.ri16(st.s4 + 0x12);
            return self.b46_g1_t185560(st, v0);
        }
        let s4 = st.s4;
        if self.ram.r32(s4) & 0x1000_0000 == 0 {
            let r = self.b46_g1_rec(st, 1);
            let a0 = self.ram.r32(r + 0x38);
            if a0 == 0 {
                let f1 = self.ram.rf32(s4 + 0x1c);
                let f0 = self.ram.rf32(st.s3 + 8);
                return self.b46_g1_t185540(st, -f1, f0, f1);
            }
            let (a, b) = (self.ram.rv4(a0 + 0x90), self.ram.rv4(st.s7 + 0x70));
            let k = self.ram.rf32(st.s3 + 8);
            let v = [(a[0] - b[0]) * k, (a[1] - b[1]) * k, (a[2] - b[2]) * k, (a[3] - b[3]) * k];
            self.ram.wv4(0x001f_4090, v);
            let c = self.ram.rv4(st.s7 + 0x70);
            self.ram.wv4(st.s7 + 0x70, [c[0] + v[0], c[1] + v[1], c[2] + v[2], c[3] + v[3]]);
            return self.b46_g1_t185568(st);
        }
        let state = self.ram.ri16(s4 + 0x12);
        if state == 0 {
            let v1 = self.ram.r16(s4 + 0x10);
            if self.ram.ri16(s4 + 0x10) != 0 {
                self.ram.w16(s4 + 0x10, v1.wrapping_sub(1));
                return self.b46_g1_t185458(st);
            }
            let f3 = self.ram.rf32(s4 + 0x24);
            let f2 = self.ram.rf32(s4 + 0x1c);
            let n = self.ram.ri16(s4 + 8) as i32 as f32;
            let f1 = (f3 - f2) / n + f2;
            self.ram.wf32(s4 + 0x1c, f1);
            let v1 = self.ram.r16(s4 + 8).wrapping_sub(1);
            self.ram.w16(s4 + 8, v1);
            if v1 != 0 {
                return self.b46_g1_t185458(st);
            }
            self.ram.wf32(s4 + 0x1c, f3);
            self.ram.w16(s4 + 0x10, self.ram.r16(s4 + 0xa));
            self.ram.w16(s4 + 0x12, self.ram.r16(s4 + 0x12).wrapping_add(1));
            return self.b46_g1_t185458(st);
        }
        if state == 1 {
            let v1 = self.ram.r16(s4 + 0x10);
            if self.ram.ri16(s4 + 0x10) != 0 {
                self.ram.w16(s4 + 0x10, v1.wrapping_sub(1));
                return self.b46_g1_t185458(st);
            }
            self.ram.w16(s4 + 0x10, self.ram.r16(s4 + 0xc));
            self.ram.w16(s4 + 0x12, 0);
            self.ram.w32(s4, self.ram.r32(s4) & 0xefff_ffff);
            return self.b46_g1_t185458(st);
        }
        self.b46_g1_t185458(st)
    }

    /// 0x184630 op 0x06 (0x1852a0): the bone's swing angle (+0x1c) while the bone is free (+4 0x20000; with a
    /// negative op +2 also the bone it names) and the debug flag 2 is off: with the bone's flag 0x20000000 half
    /// way to +0x24; else a timer (+0x10, reloaded from the named bone's +0x10 or randomly op +2 +- op +0xc
    /// frames, then the state +0x12 on); while the state is on, half way to op +4 until within 1 (the state then
    /// off); while off, following the bone the map's entry 1 names: the part's direction half way toward its
    /// +0x38 record's vector for this bone (its index among the map's 13 at +0xb4; the angle then taken from the
    /// direction, 0x185568), or with none half way to op +8. Then the part's direction from the angle
    /// (0x18a3c0). Otherwise the state is cleared and the angle taken from the direction (0x18a384).
    pub(crate) fn b46_op_06(&mut self, st: &mut B46) -> bool {
        let s4 = st.s4;
        if self.ram.r32(s4 + 4) & 0x20000 != 0 {
            let v0 = self.ram.ri16(s4 + 0x12);
            return self.b46_g1_t185560(st, v0);
        }
        if self.ram.r32(0x0020_d5dc) & 2 != 0 {
            let v0 = self.ram.ri16(s4 + 0x12);
            return self.b46_g1_t185560(st, v0);
        }
        let v0 = self.ram.ri16(st.s3 + 2) as i32;
        if v0 < 0 {
            let r = self.b46_g1_rec(st, v0.wrapping_neg() as u32);
            if self.ram.r32(r + 4) & 0x20000 != 0 {
                let v0 = self.ram.ri16(s4 + 0x12);
                return self.b46_g1_t185560(st, v0);
            }
        }
        if self.ram.r32(s4) & 0x2000_0000 != 0 {
            let f12 = self.ram.rf32(s4 + 0x24);
            let f1 = self.ram.rf32(s4 + 0x1c);
            return self.b46_g1_t185540(st, f12 - f1, 0.5, f1);
        }
        let follow = if self.ram.ri16(s4 + 0x10) != 0 {
            self.ram.w16(s4 + 0x10, self.ram.r16(s4 + 0x10).wrapping_sub(1));
            self.ram.ri16(s4 + 0x12) == 0
        } else {
            let v0 = self.ram.ri16(st.s3 + 2) as i32;
            let t = if v0 < 0 {
                let r = self.b46_g1_rec(st, v0.wrapping_neg() as u32);
                self.ram.r16(r + 0x10) as u32
            } else {
                self.b46_g1_rand_time(st)
            };
            self.ram.w16(s4 + 0x10, t as u16);
            if self.ram.ri16(s4 + 0x12) == 0 {
                self.ram.w16(s4 + 0x12, 1);
            }
            false
        };
        if follow {
            let map = self.ram.r32(st.sp + 0x30);
            let r = self.b46_g1_rec(st, 1);
            let v1 = self.ram.r32(r + 0x38);
            if v1 == 0 {
                let f12 = self.ram.rf32(st.s3 + 8);
                let f1 = self.ram.rf32(s4 + 0x1c);
                return self.b46_g1_t185540(st, f12 - f1, 0.5, f1);
            }
            st.s0 = 0;
            if self.ram.r32(st.sp + 0x2c) != self.ram.ri16(map + 0xb4) as i32 as u32 {
                st.s0 = 1;
                while (st.s0 as i32) < 0xd {
                    let v0 = self.ram.ri16(map.wrapping_add(st.s0 << 1) + 0xb4) as i32 as u32;
                    if self.ram.r32(st.sp + 0x2c) == v0 {
                        break;
                    }
                    st.s0 += 1;
                }
            }
            let a = self.ram.rv4(st.s0.wrapping_mul(0x30).wrapping_add(v1));
            let b = self.ram.rv4(st.s7 + 0x70);
            let v = [(a[0] - b[0]) * 0.5, (a[1] - b[1]) * 0.5, (a[2] - b[2]) * 0.5, (a[3] - b[3]) * 0.5];
            self.ram.wv4(0x001f_4090, v);
            let c = self.ram.rv4(st.s7 + 0x70);
            self.ram.wv4(st.s7 + 0x70, [c[0] + v[0], c[1] + v[1], c[2] + v[2], c[3] + v[3]]);
            return self.b46_g1_t185568(st);
        }
        let f12 = self.ram.rf32(st.s3 + 4);
        let f1 = self.ram.rf32(s4 + 0x1c);
        let f12 = (f12 - f1) * 0.5 + f1;
        self.ram.wf32(s4 + 0x1c, f12);
        let f0 = self.ram.rf32(st.s3 + 4);
        let mut d = self.f_1ea918(f0 - f12);
        if (self.f_1e9a78(d, 0) as i32) < 0 {
            d = self.f_1e94e8(0, d);
        }
        // s0 holds the double here: its low word kept.
        st.s0 = d as u32;
        if (self.f_1e9a78(d, f64::to_bits(1.0)) as i32) < 0 {
            self.ram.w16(s4 + 0x12, 0);
        }
        self.b46_g1_t185458(st)
    }

    /// 0x184630 op 0x07 (0x185578): when the part is on (8): with the bone's +4 flag 0x4000000 the part's
    /// direction a quarter of the way back to the rest vector 0x1f6fb0, else toward the target (`b46_g1_aim`,
    /// carried into the frame of the record's +8 part's matrix through its +0x10 one), a quarter of it, x clamped
    /// to +-op +4 and z to +-op +8, added. Then the motion slot of the op's part (0x16e44c), when it has a part
    /// record, gets the part's direction's x (negated when op +0xc is 0) and z (0x107370).
    pub(crate) fn b46_op_07(&mut self, st: &mut B46) -> bool {
        if self.ram.r32(st.s7) & 8 != 0 {
            st.s0 = st.s7 + 0x70;
            if self.ram.r32(st.s4 + 4) & 0x0400_0000 != 0 {
                st.s1 = 0x001f_0000;
                let s0 = st.s0;
                self.f_1d7570(0x001f_4090, 0x001f_6fb0, s0);
                self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.75);
                self.f_1d7558(s0, s0, 0x001f_4090);
            } else {
                self.b46_g1_aim(st);
                let sp = st.sp;
                let a2 = self.ram.r32(sp + 0x28).wrapping_add(self.ram.r32(sp + 0x2c).wrapping_mul(0x90));
                let a1 = self.ram.r32(sp + 0x24).wrapping_add(self.ram.r32(a2 + 8) << 6);
                st.s0 = 0x001f_0000;
                self.f_1d7370(0x001f_4130, a1, a2 + 0x10, 0.0);
                self.f_1d7438(0x001f_4130, 0x001f_4130, 0, 0.0);
                self.ram.wv4(0x001f_4160, [0.0, 0.0, 0.0, 1.0]);
                self.f_1d7340(0x001f_4090, 0x001f_4130, 0x001f_4090);
                self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.25);
                st.s0 = 0x001f_4090;
                let (a, b) = (self.ram.rf32(st.s3 + 4), self.ram.rf32(st.s3 + 8));
                let mut v = self.ram.rv4(0x001f_4090);
                v[0] = v[0].max(0.0 - a);
                v[2] = v[2].max(0.0 - b);
                v[0] = v[0].min(a);
                v[2] = v[2].min(b);
                self.ram.wv4(0x001f_4090, v);
                st.s1 = st.s7 + 0x70;
                let s1 = st.s1;
                self.f_1d7570(0x001f_4090, 0x001f_4090, s1);
                self.f_1d7558(s1, s1, 0x001f_4090);
            }
        }
        let a0 = self.ram.r32(st.sp + 0x20);
        let slot = self.f_16e44c(a0, self.ram.ri16(st.s3 + 2) as i32 as u32);
        st.s1 = slot;
        if (slot as i32) < 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let a0 = self.ram.r32(st.sp + 0x20);
        let parts = self.ram.r32(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c) + 8);
        let rec = (slot << 7).wrapping_add(parts);
        if rec == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let mut f12 = self.ram.rf32(st.s7 + 0x70);
        if self.ram.rf32(st.s3 + 0xc) == 0.0 {
            f12 = -f12;
        }
        let f13 = self.ram.rf32(st.s7 + 0x78);
        self.f_107370(rec, f12, f13);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x08 (0x1857a4): unless the bone is held (+4 0x40000): the part's scale (+0x64) a quarter of
    /// the way to the bone's +0x20 (with a negative op +2 the named bone's, which also gives the rate f20 from its
    /// +0x24 plus +0x14 / +0x18 and runs its timer +8, its flag 0x40000000 cleared at the end); the bone's own
    /// timer +8 likewise. With two sources (the flag 0x40000000 on either) the part's direction moves f20 (0.25,
    /// or the bone's +0x24) of the way to the bone's +0x40 / +0x50 as the state (+0x12) flips with the timer
    /// +0x10 (reloaded from the named bone's +0x10 + +0x34 or randomly op +2 +- op +0xc frames); else the state
    /// is cleared and the direction moves an eighth of the way to the angles op +4..+0xc (0x121b64, on the stack).
    pub(crate) fn b46_op_08(&mut self, st: &mut B46) -> bool {
        let s4 = st.s4;
        if self.ram.r32(s4 + 4) & 0x40000 != 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        st.f20 = 0.25;
        let v0 = self.ram.ri16(st.s3 + 2) as i32;
        st.s1 = 0;
        let sp = st.sp;
        let f0 = if v0 < 0 {
            let map = self.ram.r32(sp + 0x30);
            let w = self.ram.ri16(map.wrapping_add((v0.wrapping_neg() as u32) << 1)) as i32 as u32;
            self.ram.w32(sp + 0x44, w);
            let rec = |m: &Self| m.ram.r32(sp + 0x34).wrapping_add(m.ram.r32(sp + 0x44).wrapping_mul(0x70));
            let a0 = rec(self);
            if self.ram.r32(a0 + 4) & 0x40000 != 0 {
                st.s3 = st.s3.wrapping_add(0x10);
                return true;
            }
            st.s1 = 1;
            let f1 = self.ram.rf32(a0 + 0x24);
            if self.ram.r32(a0) & 0x4000_0000 != 0 {
                st.s1 = 2;
            }
            if f1 != 0.0 {
                if self.ram.ri16(s4 + 0x12) != 0 {
                    st.f20 = f1 + self.ram.rf32(a0 + 0x14);
                } else {
                    let r = rec(self);
                    st.f20 = self.ram.rf32(r + 0x24) + self.ram.rf32(r + 0x18);
                }
            }
            let a0 = rec(self);
            if self.ram.ri16(a0 + 8) != 0 {
                let v = self.ram.r16(a0 + 8).wrapping_sub(1);
                self.ram.w16(a0 + 8, v);
                if v == 0 {
                    self.ram.w32(a0, self.ram.r32(a0) & 0xbfff_ffff);
                }
            }
            let r = rec(self);
            self.ram.rf32(r + 0x20)
        } else {
            let f1 = self.ram.rf32(s4 + 0x24);
            st.s1 += 1;
            if f1 != 0.0 {
                st.f20 = f1;
            }
            self.ram.rf32(s4 + 0x20)
        };
        let f2 = self.ram.rf32(st.s7 + 0x64);
        self.ram.wf32(st.s7 + 0x64, (f0 - f2) * 0.25 + f2);
        let a0 = self.ram.r32(s4);
        if a0 & 0x4000_0000 != 0 {
            st.s1 += 1;
        }
        if self.ram.ri16(s4 + 8) != 0 {
            let v = self.ram.r16(s4 + 8).wrapping_sub(1);
            self.ram.w16(s4 + 8, v);
            if v == 0 {
                self.ram.w32(s4, a0 & 0xbfff_ffff);
            }
        }
        if (st.s1 as i32) < 2 {
            if self.ram.ri16(s4 + 0x12) != 0 {
                self.ram.w16(s4 + 0x12, 0);
            }
            self.ram.w32(sp, self.ram.r32(st.s3 + 4));
            self.ram.w32(sp + 4, self.ram.r32(st.s3 + 8));
            self.ram.w32(sp + 8, self.ram.r32(st.s3 + 0xc));
            self.ram.w32(sp + 0xc, 0);
            self.f_121b64(sp, sp);
            let (a, b) = (self.ram.rv4(sp), self.ram.rv4(st.s7 + 0x70));
            let v = [(a[0] - b[0]) * 0.125, (a[1] - b[1]) * 0.125, (a[2] - b[2]) * 0.125, (a[3] - b[3]) * 0.125];
            self.ram.wv4(sp, v);
            let c = self.ram.rv4(st.s7 + 0x70);
            self.ram.wv4(st.s7 + 0x70, [c[0] + v[0], c[1] + v[1], c[2] + v[2], c[3] + v[3]]);
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        if self.ram.ri16(s4 + 0x10) != 0 {
            self.ram.w16(s4 + 0x10, self.ram.r16(s4 + 0x10).wrapping_sub(1));
        } else {
            if (self.ram.ri16(st.s3 + 2) as i32) < 0 {
                let r = self.ram.r32(sp + 0x34).wrapping_add(self.ram.r32(sp + 0x44).wrapping_mul(0x70));
                let v1 = self.ram.r16(r + 0x10).wrapping_add(self.ram.r16(r + 0x34));
                self.ram.w16(s4 + 0x10, v1);
            } else {
                let t = self.b46_g1_rand_time(st);
                self.ram.w16(s4 + 0x10, t as u16);
            }
            self.ram.w16(s4 + 0x12, self.ram.r16(s4 + 0x12) ^ 1);
        }
        let src = if self.ram.ri16(s4 + 0x12) != 0 { s4 + 0x40 } else { s4 + 0x50 };
        let (a, b) = (self.ram.rv4(src), self.ram.rv4(st.s7 + 0x70));
        let k = st.f20;
        let v = [(a[0] - b[0]) * k, (a[1] - b[1]) * k, (a[2] - b[2]) * k, (a[3] - b[3]) * k];
        self.ram.wv4(sp, v);
        let c = self.ram.rv4(st.s7 + 0x70);
        self.ram.wv4(st.s7 + 0x70, [c[0] + v[0], c[1] + v[1], c[2] + v[2], c[3] + v[3]]);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x09 (0x185aec): the mapped part's direction angles (0x1f4090, 0x121ac4): with op +4 not 0 and
    /// a heading of 0..180 the pitch is scaled by the heading's nearness to 90 (f20 = heading / 90, or (180 -
    /// heading) / 90 past 90) and the heading set to -90; with op +4 0 and a heading of -180..0 likewise (f20 =
    /// heading / -90, or (heading + 180) / 90 below -90) and the heading set to 90; the twist 0, made the part's
    /// direction (0x1878c4). Other headings: nothing.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub(crate) fn b46_op_09(&mut self, st: &mut B46) -> bool {
        let p = self.b46_part(st);
        self.f_121ac4(0x001f_4090, p + 0x70);
        let f0 = self.ram.rf32(st.s3 + 4);
        let f1 = self.ram.rf32(0x001f_4094);
        let h = if f0 != 0.0 {
            if !(0.0 <= f1) {
                st.s3 = st.s3.wrapping_add(0x10);
                return true;
            }
            st.f20 = if 90.0 < f1 { (180.0 - f1) / 90.0 } else { f1 / 90.0 };
            -90.0
        } else {
            if !(f1 <= 0.0) {
                st.s3 = st.s3.wrapping_add(0x10);
                return true;
            }
            st.f20 = if f1 < -90.0 { (f1 + 180.0) / 90.0 } else { self.ram.rf32(0x001f_4094) / -90.0 };
            90.0
        };
        let f0 = st.f20 * self.ram.rf32(0x001f_4090);
        self.ram.wf32(0x001f_4090, f0);
        self.ram.wf32(0x001f_4094, h);
        self.ram.w32(0x001f_4098, 0);
        self.b46_t1878c4(st, 0x001f_4070)
    }

    /// 0x184630 op 0x0a (0x185c58): when the part is on (8): its direction a quarter of the way back to the rest
    /// vector 0x1f6fb0 and its +0x54 a quarter of the way to op +4 (in doubles, 0x18a030).
    pub(crate) fn b46_op_0a(&mut self, st: &mut B46) -> bool {
        st.s0 = st.s7 + 0x70;
        if self.ram.r32(st.s7) & 8 == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        st.s1 = 0x001f_0000;
        let s0 = st.s0;
        self.f_1d7570(0x001f_4090, 0x001f_6fb0, s0);
        self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.25);
        self.f_1d7558(s0, s0, 0x001f_4090);
        // s1 / s0 hold doubles from here: their low words kept.
        let s1 = self.f_1ea918(self.ram.rf32(st.s7 + 0x54));
        st.s1 = s1 as u32;
        let s0 = self.f_1ea918(self.ram.rf32(st.s3 + 4));
        st.s0 = s0 as u32;
        let cur = self.f_1ea918(self.ram.rf32(st.s7 + 0x54));
        let d = self.f_1e94e8(s0, cur);
        let d = self.f_1e9550(d, f64::to_bits(0.25));
        let v0 = self.f_1e9490(s1, d);
        self.b46_t18a030(st, v0)
    }

    /// 0x184af0 / 0x1855dc (ops 3 and 7): 0x1f4090 = the unit vector from the bone's matrix origin (a1's a3,
    /// +0x30) to its target: the bone's +0x38 vector, or 0x1f4520 when the debug flag 1 (gp - 0x6914) is on or
    /// it has none (0x1d7400).
    fn b46_g1_aim(&mut self, st: &mut B46) {
        let sp = st.sp;
        let org = (self.ram.r32(sp + 0x2c) << 6).wrapping_add(self.ram.r32(sp + 0x24)) + 0x30;
        let t = self.ram.r32(st.s4 + 0x38);
        let src = if self.ram.r32(0x0020_d5dc) & 1 == 0 && t != 0 { t } else { 0x001f_4520 };
        let (a, b) = (self.ram.rv4(src), self.ram.rv4(org));
        self.ram.wv4(0x001f_4090, [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]);
        self.f_1d7400(0x001f_4090, 0x001f_4090, 0, 0.0);
    }

    /// The matrix (a1's, 0x40 bytes) of the op's part index through the model's map (op 3).
    fn b46_g1_matrix(&self, st: &B46) -> u32 {
        let i = self.ram.ri16(st.s3 + 2) as i32 as u32;
        let m = self.ram.ri16(self.ram.r32(st.sp + 0x30).wrapping_add(i << 1)) as i32 as u32;
        self.ram.r32(st.sp + 0x24).wrapping_add(m << 6)
    }

    /// The bone record the model's map gives entry `i` (+0x34's records, 0x70 bytes).
    fn b46_g1_rec(&self, st: &B46, i: u32) -> u32 {
        let map = self.ram.r32(st.sp + 0x30);
        let m = self.ram.ri16(map.wrapping_add(i << 1)) as i32 as u32;
        m.wrapping_mul(0x70).wrapping_add(self.ram.r32(st.sp + 0x34))
    }

    /// 0x185364 / 0x1859a0 (ops 6 and 8): a random time op +2 +- op +0xc (rand x 2 op +0xc / 2^31 - op +0xc,
    /// truncated, plus op +2's half-word).
    fn b46_g1_rand_time(&mut self, st: &B46) -> u32 {
        let r = self.f_1ebc38();
        let f0 = self.ram.rf32(st.s3 + 0xc);
        let f2 = -f0;
        let f0 = (f0 + f0) * r as i32 as f32;
        let f0 = f0 * f32::from_bits(0x3000_0000);
        let f2 = f2 + f0;
        (f2 as i32 as u32).wrapping_add(self.ram.r16(st.s3 + 2) as u32)
    }

    /// 0x1850d0 (ops 3 and 4): a0 = a1 + 0x1f4090 (0x1d7558), the next op.
    fn b46_g1_t1850d0(&mut self, st: &mut B46, a0: u32, a1: u32) -> bool {
        self.f_1d7558(a0, a1, 0x001f_4090);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x185458 / 0x18545c (ops 5 and 6): the part's direction from the bone's angle +0x1c (0x18a3c0), the next
    /// op.
    fn b46_g1_t185458(&mut self, st: &mut B46) -> bool {
        let f12 = self.ram.rf32(st.s4 + 0x1c);
        self.f_18a3c0(st.s7 + 0x70, f12);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x185540 (ops 5 and 6): the bone's angle +0x1c = f12 x f0 + f1, the part's direction from it (0x18a3c0),
    /// the next op.
    fn b46_g1_t185540(&mut self, st: &mut B46, f12: f32, f0: f32, f1: f32) -> bool {
        let f12 = f12 * f0 + f1;
        self.ram.wf32(st.s4 + 0x1c, f12);
        self.f_18a3c0(st.s7 + 0x70, f12);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x18555c / 0x185560 (ops 5 and 6): the bone's state +0x12 cleared when v0 (its value) is not 0, then the
    /// angle +0x1c from the part's direction (0x185568).
    fn b46_g1_t185560(&mut self, st: &mut B46, v0: i16) -> bool {
        if v0 != 0 {
            self.ram.w16(st.s4 + 0x12, 0);
        }
        self.b46_g1_t185568(st)
    }

    /// 0x185568 (ops 5 and 6): the bone's angle +0x1c from the part's direction (0x18a384), the next op.
    fn b46_g1_t185568(&mut self, st: &mut B46) -> bool {
        let f0 = self.f_18a384(st.s7 + 0x70);
        self.ram.wf32(st.s4 + 0x1c, f0);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }
    // ---- group G1: end

    // ---- group G2 (ops 0x0b..0x11): begin
    /// 0x184630 op 0x0b (0x185d00): the bone bent toward the middle of two parts (op +8 / +0xc, part indices
    /// through the model's map): the rest direction's angles kept once in the bone record (+0x58 / +0x5c, flag
    /// 0x200000, when op +1 has 0x80); the limit f23 = |op +4|; the middle direction (the two parts' +0x70 halved,
    /// made unit) has its angles at 0x1f40a0; its heading against op +2's angle (a half turn more when op +4 is
    /// negative): within the limit the bend (1 - difference / limit) x its pitch is made (0x186d28 / 0x1878c4),
    /// else only the rest frame kept (0x186e4c).
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // the program's bc1f: NaN takes the false side
    pub(crate) fn b46_op_0b(&mut self, st: &mut B46) -> bool {
        self.b46_g2_rest(st, 0x0020_0000, 0x001f_40a0);
        st.f23 = self.b46_g2_abs(st, self.ram.rf32(st.s3 + 4));
        self.f_121ac4(0x001f_4090, st.s7 + 0x70);
        let a1 = self.b46_g2_mapped(st, self.ram.rf32(st.s3 + 8)) + 0x70;
        let v0 = self.b46_g2_mapped(st, self.ram.rf32(st.s3 + 0xc)) + 0x70;
        let (a, b) = (self.ram.rv4(a1), self.ram.rv4(v0));
        self.ram.wv4(0x001f_40a0, [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]);
        let h = self.ram.rv4(0x001f_40a0).map(|c| c * 0.5);
        self.ram.wv4(0x001f_40a0, h);
        let n = Self::b46_g2_unit(self.ram.rv4(0x001f_40a0));
        self.ram.wv4(0x001f_40a0, n);
        self.f_121ac4(0x001f_40a0, 0x001f_40a0);
        let base = self.ram.ri16(st.s3 + 2) as i32 as f32;
        let ang = if self.ram.rf32(st.s3 + 4) < 0.0 { Self::b46_g2_wrap(base + 180.0) } else { base };
        let f20 = Self::b46_g2_wrap(self.ram.rf32(0x001f_40a4) - ang);
        st.f20 = self.b46_g2_abs(st, f20);
        if !(st.f20 <= st.f23) {
            return self.b46_g2_t186e4c(st);
        }
        st.f20 = self.b46_g2_bend(st, 0x001f_40a0);
        st.f20 = self.b46_g2_limit(st, st.f20);
        self.b46_g2_finish(st, base)
    }

    /// 0x184630 op 0x0c (0x186264): as op 0x0b with the two parts' (op +8 / +0xc) own angles (0x121ac4 into the
    /// frame at +0 / +0x10): each heading within the limit f23 (= |op +4|) of op +2's angle bends by its pitch (the
    /// larger bend when both are); when neither is, only the rest frame kept (0x186e4c).
    pub(crate) fn b46_op_0c(&mut self, st: &mut B46) -> bool {
        let sp = st.sp;
        self.b46_g2_rest(st, 0x0020_0000, 0x001f_40a0);
        st.f23 = self.b46_g2_abs(st, self.ram.rf32(st.s3 + 4));
        st.s0 = 0xb0;
        self.f_121ac4(0x001f_4090, st.s7 + 0x70);
        let a1 = self.b46_g2_mapped(st, self.ram.rf32(st.s3 + 8)) + 0x70;
        self.f_121ac4(sp, a1);
        let a1 = self.b46_g2_mapped(st, self.ram.rf32(st.s3 + 0xc)) + 0x70;
        self.f_121ac4(sp + 0x10, a1);
        if self.ram.rf32(st.s3 + 4) < 0.0 {
            st.f20 = Self::b46_g2_wrap(self.ram.ri16(st.s3 + 2) as i32 as f32 + 180.0);
            st.f21 = self.ram.rf32(sp + 4) - st.f20;
            st.f22 = self.ram.rf32(sp + 0x14) - st.f20;
        } else {
            let f1 = self.ram.ri16(st.s3 + 2) as i32 as f32;
            st.f21 = self.ram.rf32(sp + 4) - f1;
            st.f22 = self.ram.rf32(sp + 0x14) - f1;
        }
        st.s1 = 0;
        st.f21 = Self::b46_g2_wrap(st.f21);
        st.f20 = self.b46_g2_abs(st, st.f21);
        if st.f20 <= st.f23 {
            st.f21 = self.b46_g2_bend(st, sp);
            st.s1 = st.s1.wrapping_add(1);
        }
        st.f22 = Self::b46_g2_wrap(st.f22);
        st.f20 = self.b46_g2_abs(st, st.f22);
        if st.f20 <= st.f23 {
            st.f22 = self.b46_g2_bend(st, sp + 0x10);
            st.s1 = st.s1.wrapping_add(2);
        }
        if st.s1 == 0 {
            return self.b46_g2_t186e4c(st);
        }
        if st.s1 == 2 || (st.s1 == 3 && st.f21 < st.f22) {
            st.f21 = st.f22;
        }
        st.f21 = self.b46_g2_limit(st, st.f21);
        let base = self.ram.ri16(st.s3 + 2) as i32 as f32;
        self.b46_g2_finish(st, base)
    }

    /// 0x184630 op 0x0d (0x1868c4): as op 0x0b with the op's part itself (its +0x70's angles at 0x1f40a0) against
    /// the angle op +8 (a half turn more when op +4 is negative), the twist from op +0xc.
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // the program's bc1f: NaN takes the false side
    pub(crate) fn b46_op_0d(&mut self, st: &mut B46) -> bool {
        self.b46_g2_rest(st, 0x0020_0000, 0x001f_40a0);
        st.f23 = self.b46_g2_abs(st, self.ram.rf32(st.s3 + 4));
        self.f_121ac4(0x001f_4090, st.s7 + 0x70);
        let p = self.b46_part(st);
        self.f_121ac4(0x001f_40a0, p + 0x70);
        let base = self.ram.rf32(st.s3 + 8);
        let ang = if self.ram.rf32(st.s3 + 4) < 0.0 { Self::b46_g2_wrap(base + 180.0) } else { base };
        let f20 = Self::b46_g2_wrap(self.ram.rf32(0x001f_40a4) - ang);
        st.f20 = self.b46_g2_abs(st, f20);
        if !(st.f20 <= st.f23) {
            return self.b46_g2_t186e4c(st);
        }
        st.f20 = self.b46_g2_bend(st, 0x001f_40a0);
        st.f20 = self.b46_g2_limit(st, st.f20);
        let base = self.ram.rf32(st.s3 + 0xc);
        self.b46_g2_finish(st, base)
    }

    /// 0x184630 op 0x0e (0x186ed4): the part's direction (+0x70) the unit middle of two parts' (op +4 / +8, through
    /// the model's map) directions (0x1f40a0 their half sum).
    pub(crate) fn b46_op_0e(&mut self, st: &mut B46) -> bool {
        let a1 = self.b46_g2_mapped(st, self.ram.rf32(st.s3 + 4)) + 0x70;
        let v0 = self.b46_g2_mapped(st, self.ram.rf32(st.s3 + 8)) + 0x70;
        let (a, b) = (self.ram.rv4(a1), self.ram.rv4(v0));
        self.ram.wv4(0x001f_40a0, [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]);
        let h = self.ram.rv4(0x001f_40a0).map(|c| c * 0.5);
        self.ram.wv4(0x001f_40a0, h);
        let n = Self::b46_g2_unit(self.ram.rv4(0x001f_40a0));
        self.ram.wv4(st.s7 + 0x70, n);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x0f (0x186fa8): the bone's frame (the frame data a2 + 0x90 a3, its rows at +0x10) turned: the
    /// rest direction's angles kept once (+0x58 / +0x5c, flag 0x100000), with half a turn of twist when op +0xc is
    /// not 0, made a matrix (0x1f4130); the middle of two parts' (op +4 / +8) directions made a matrix (0x1f4170);
    /// the frame's rows = 0x1f4170's rows through 0x1f4130 (its +0x40 kept through 0x1f4090).
    pub(crate) fn b46_op_0f(&mut self, st: &mut B46) -> bool {
        let data = self.b46_g2_data(st);
        if self.ram.r32(st.s4 + 4) & 0x0010_0000 == 0 {
            self.b46_g2_rest(st, 0x0010_0000, 0x001f_4090);
        }
        if self.ram.rf32(st.s3 + 0xc) != 0.0 {
            st.f20 = Self::b46_g2_wrap(self.ram.rf32(st.s4 + 0x5c) + 180.0);
            self.ram.wf32(0x001f_4090, self.ram.rf32(st.s4 + 0x58));
            self.ram.wf32(0x001f_4094, st.f20);
        } else {
            self.ram.wf32(0x001f_4090, self.ram.rf32(st.s4 + 0x58));
            self.ram.wf32(0x001f_4094, self.ram.rf32(st.s4 + 0x5c));
        }
        self.ram.w32(0x001f_4098, 0);
        self.ram.w32(0x001f_409c, 0);
        st.s0 = 0x001f_0000;
        self.f_121b64(0x001f_4090, 0x001f_4090);
        self.f_16ea48(0x001f_4130, 0x001f_4090);
        let a0 = self.b46_g2_mapped(st, self.ram.rf32(st.s3 + 4)) + 0x70;
        let v0 = self.b46_g2_mapped(st, self.ram.rf32(st.s3 + 8)) + 0x70;
        st.s0 = 0x001f_4090;
        let (a, b) = (self.ram.rv4(a0), self.ram.rv4(v0));
        self.ram.wv4(0x001f_4090, [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]);
        let h = self.ram.rv4(0x001f_4090).map(|c| c * 0.5);
        self.ram.wv4(0x001f_4090, h);
        self.f_16ea48(0x001f_4170, 0x001f_4090);
        self.ram.copy(0x001f_4090, data + 0x40, 16);
        self.b46_g2_mat(data + 0x10, 0x001f_4130, 0x001f_4170);
        self.ram.copy(data + 0x40, 0x001f_4090, 16);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x10 (0x187258): the part's pitch (0x1f40a0, of its +0x70) scaled: by op +8 (op +1 bit 4), else
    /// by how far its heading is from op +4 (bit 1: op +8 x the distance from a half turn / 90 when past 90 degrees,
    /// that distance doubled with bit 2 and zero past 90; without bit 1: op +8 x (1 - |difference| / 0x2056c0's
    /// constant)); then made the part's direction (+0x70, 0x121b64), or with op +1 bit 0x80 the bone's frame turned
    /// as op 0x0f does (the rest angles kept once with flag 0x100000).
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // the program's bc1f: NaN takes the false side
    pub(crate) fn b46_op_10(&mut self, st: &mut B46) -> bool {
        if self.ram.r8(st.s3 + 1) & 0x80 != 0 && self.ram.r32(st.s4 + 4) & 0x0010_0000 == 0 {
            self.b46_g2_rest(st, 0x0010_0000, 0x001f_4090);
        }
        let p = self.b46_part(st);
        self.f_121ac4(0x001f_40a0, p + 0x70);
        'scale: {
            if self.ram.r8(st.s3 + 1) & 4 != 0 {
                st.f20 = self.ram.rf32(st.s3 + 8);
                break 'scale;
            }
            st.f20 = Self::b46_g2_wrap(self.ram.rf32(0x001f_40a4) - self.ram.rf32(st.s3 + 4));
            if self.ram.r8(st.s3 + 1) & 1 != 0 {
                st.f20 = self.b46_g2_abs(st, st.f20);
                let f1 = 90.0f32;
                if !(f1 < st.f20) {
                    st.f20 = self.ram.rf32(st.s3 + 8);
                    break 'scale;
                }
                if self.ram.r8(st.s3 + 1) & 2 != 0 {
                    let f0 = 180.0 - st.f20;
                    st.f20 = f0 + f0;
                    if f1 < st.f20 {
                        st.f20 = 0.0;
                        break 'scale;
                    }
                } else {
                    st.f20 = 180.0 - st.f20;
                }
                st.f20 = st.f20 / 90.0 * self.ram.rf32(st.s3 + 8);
            } else {
                let mut s0 = self.f_1ea918(st.f20);
                if (self.f_1e9a78(s0, 0) as i32) < 0 {
                    s0 = self.f_1e94e8(0, s0);
                }
                let v0 = self.f_1e97f8(s0, self.ram.r64(0x0020_56c0));
                s0 = self.f_1e94e8(0x3ff0_0000_0000_0000, v0);
                st.s0 = s0 as u32;
                let v0 = self.f_1ea918(self.ram.rf32(st.s3 + 8));
                let v0 = self.f_1e9550(s0, v0);
                st.f20 = self.f_1e9d20(v0);
            }
        }
        st.s0 = 0x001f_4070;
        let f0 = st.f20 * self.ram.rf32(0x001f_40a0);
        self.ram.wf32(0x001f_40a0, f0);
        if self.ram.r8(st.s3 + 1) & 0x80 == 0 {
            self.f_121b64(st.s7 + 0x70, 0x001f_40a0);
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        self.f_121b64(0x001f_40a0, 0x001f_40a0);
        self.f_16ea48(0x001f_4170, 0x001f_40a0);
        self.ram.wf32(0x001f_4090, self.ram.rf32(st.s4 + 0x58));
        self.ram.wf32(0x001f_4094, self.ram.rf32(st.s4 + 0x5c));
        self.ram.w32(0x001f_4098, 0);
        self.ram.w32(0x001f_409c, 0);
        self.f_121b64(0x001f_4090, 0x001f_4090);
        self.f_16ea48(0x001f_4130, 0x001f_4090);
        let data = self.b46_g2_data(st);
        self.ram.copy(0x001f_4090, data + 0x40, 16);
        self.b46_g2_mat(data + 0x10, 0x001f_4130, 0x001f_4170);
        self.ram.copy(data + 0x40, 0x001f_4090, 16);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x11 (0x18763c): the part's swing (its flags +0: bit 8 on, 0x10 / 0x20 a swing asked for): the
    /// pitch kept in the bone record (+0x1c) rises by 30 a step up to f23 (op +8; op +4 and the twist op +0xc + a
    /// half turn with flag 0x10) and ends there (flags 0x30 / 0x800000 cleared), or, on the other side of the
    /// heading 0x1f40a4, falls by 30 and turns over (0x800000, the twist a half turn more); the part's direction
    /// from (pitch, twist) (0x1878c4). With bit 8 off the pitch is only read back into +0x1c.
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // the program's bc1f: NaN takes the false side
    pub(crate) fn b46_op_11(&mut self, st: &mut B46) -> bool {
        let v1 = self.ram.r32(st.s7);
        if v1 & 8 == 0 {
            self.f_121ac4(0x001f_40a0, st.s7 + 0x70);
            self.ram.wf32(st.s4 + 0x1c, self.ram.rf32(0x001f_40a0));
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        if v1 & 0x30 == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        self.f_121ac4(0x001f_40a0, st.s7 + 0x70);
        if self.ram.r32(st.s7) & 0x10 == 0 {
            st.f23 = self.ram.rf32(st.s3 + 8);
            st.f20 = self.ram.rf32(st.s3 + 0xc);
        } else {
            st.f20 = self.ram.rf32(st.s3 + 0xc) + 180.0;
            st.f23 = self.ram.rf32(st.s3 + 4);
            st.f20 = Self::b46_g2_wrap(st.f20);
            let v1 = self.ram.r32(st.s7);
            if v1 & 0x20 != 0 {
                self.ram.w32(st.s7, v1 & 0xffff_ffdf);
                self.ram.w32(st.s4 + 4, self.ram.r32(st.s4 + 4) & 0xff7f_ffff);
            }
        }
        st.s1 = 1;
        if self.ram.r32(st.s4 + 4) & 0x0080_0000 == 0 {
            let f1 = self.ram.rf32(0x001f_40a4);
            if st.f20 < 0.0 || st.f20 == 180.0 {
                st.s1 = (f1 < 0.0) as u32;
            } else {
                st.s1 = !(f1 < 0.0) as u32;
            }
        }
        if st.s1 == 0 {
            let f1 = self.ram.rf32(st.s4 + 0x1c) - 30.0;
            self.ram.wf32(st.s4 + 0x1c, f1);
            if f1 <= 0.0 {
                self.ram.wf32(st.s4 + 0x1c, -f1);
                self.ram.w32(st.s4 + 4, self.ram.r32(st.s4 + 4) | 0x0080_0000);
            } else {
                st.f20 = Self::b46_g2_wrap(st.f20 + 180.0);
            }
        } else {
            let f1 = self.ram.rf32(st.s4 + 0x1c) + 30.0;
            self.ram.wf32(st.s4 + 0x1c, f1);
            if st.f23 <= f1 {
                self.ram.wf32(st.s4 + 0x1c, st.f23);
                self.ram.w32(st.s7, self.ram.r32(st.s7) & 0xffff_ffcf);
                self.ram.w32(st.s4 + 4, self.ram.r32(st.s4 + 4) & 0xff7f_ffff);
            }
        }
        self.ram.wf32(0x001f_4090, self.ram.rf32(st.s4 + 0x1c));
        self.ram.wf32(0x001f_4094, st.f20);
        self.ram.w32(0x001f_4098, 0);
        self.ram.w32(0x001f_409c, 0);
        self.b46_t1878c4(st, 0x001f_4070)
    }

    /// Ops 0x0b..0x11's frame data: 0x184630's argument a2 + 0x90 x a3.
    fn b46_g2_data(&self, st: &B46) -> u32 {
        let a2 = self.ram.r32(st.sp + 0x28);
        let a3 = self.ram.r32(st.sp + 0x2c);
        a2.wrapping_add(a3.wrapping_mul(0x90))
    }

    /// The part (+0x38's records) of the float index `f` (truncated) through the model's map (+0x30).
    fn b46_g2_mapped(&self, st: &B46, f: f32) -> u32 {
        let i = f as i32 as u32;
        let m = self.ram.ri16(self.ram.r32(st.sp + 0x30).wrapping_add(i << 1)) as i32 as u32;
        self.ram.r32(st.sp + 0x38).wrapping_add(m.wrapping_mul(0xb0))
    }

    /// The rest direction's angles kept once (ops 0x0b..0x10): `at` = the rest vector 0x1f6fb0 through the frame's
    /// rows (the frame data + 0x10), its angles (0x121ac4) into the bone record's +0x58 / +0x5c, `flag` set in its
    /// +4. For flag 0x200000 (ops 0x0b..0x0d) only when op +1 has 0x80 and the flag is clear; ops 0x0f / 0x10 test
    /// their own conditions first.
    fn b46_g2_rest(&mut self, st: &mut B46, flag: u32, at: u32) {
        if flag == 0x0020_0000 && (self.ram.r8(st.s3 + 1) & 0x80 == 0 || self.ram.r32(st.s4 + 4) & flag != 0) {
            return;
        }
        let data = self.b46_g2_data(st);
        self.f_17b094(at, data + 0x10, 0x001f_6fb0);
        self.f_121ac4(at, at);
        self.ram.wf32(st.s4 + 0x58, self.ram.rf32(at));
        self.ram.wf32(st.s4 + 0x5c, self.ram.rf32(at + 4));
        self.ram.w32(st.s4 + 4, self.ram.r32(st.s4 + 4) | flag);
    }

    /// |x| through the C library's doubles (the double's low word left in s0).
    fn b46_g2_abs(&mut self, st: &mut B46, x: f32) -> f32 {
        let mut s0 = self.f_1ea918(x);
        if (self.f_1e9a78(s0, 0) as i32) < 0 {
            s0 = self.f_1e94e8(0, s0);
        }
        st.s0 = s0 as u32;
        self.f_1e9d20(s0)
    }

    /// The bend of the angle difference f20 within the limit f23: op +1's low bits 1 square it over the limit,
    /// bits 0xc scale the pitch at `at` (4: 1.25, 8: 1.5, 0xc: 2); the result (1 - f20 / f23) x that pitch.
    fn b46_g2_bend(&mut self, st: &mut B46, at: u32) -> f32 {
        if self.ram.r8(st.s3 + 1) & 3 == 1 {
            let f0 = st.f20 / st.f23;
            st.f20 *= f0;
        }
        match self.ram.r8(st.s3 + 1) & 0xc {
            8 => self.ram.wf32(at, self.ram.rf32(at) * 1.5),
            4 => self.ram.wf32(at, self.ram.rf32(at) * 1.25),
            0xc => {
                let f0 = self.ram.rf32(at);
                self.ram.wf32(at, f0 + f0);
            }
            _ => {}
        }
        let f1 = st.f20 / st.f23;
        (1.0 - f1) * self.ram.rf32(at)
    }

    /// The bend `f` limited (op +1 0x10: at most 90, 0x20: halved) and made the bend 0x1f4090 (op +1 0x80: at once,
    /// else half way from the old one): the limited bend.
    fn b46_g2_limit(&mut self, st: &mut B46, mut f: f32) -> f32 {
        if self.ram.r8(st.s3 + 1) & 0x10 != 0 && 90.0 < f {
            f = 90.0;
        }
        if self.ram.r8(st.s3 + 1) & 0x20 != 0 {
            f *= 0.5;
        }
        if self.ram.r8(st.s3 + 1) & 0x80 != 0 {
            self.ram.wf32(0x001f_4090, f);
        } else {
            let f2 = self.ram.rf32(0x001f_4090);
            self.ram.wf32(0x001f_4090, (f - f2) * 0.5 + f2);
        }
        f
    }

    /// Ops 0x0b..0x0d's end: the twist f20 = `base` (a half turn more when op +4 is negative and op +1 has 0x40);
    /// with op +1 0x80 the frame turned (0x186d28), else the twist 0x1f4094 eased a quarter of the way to it and the
    /// part's direction made (0x1878c4).
    fn b46_g2_finish(&mut self, st: &mut B46, base: f32) -> bool {
        if self.ram.rf32(st.s3 + 4) < 0.0 && self.ram.r8(st.s3 + 1) & 0x40 != 0 {
            st.f20 = Self::b46_g2_wrap(base + 180.0);
        } else {
            st.f20 = base;
        }
        st.s0 = 0x001f_0000;
        if self.ram.r8(st.s3 + 1) & 0x80 != 0 {
            return self.b46_g2_t186d28(st);
        }
        let f2 = self.ram.rf32(0x001f_4094);
        self.ram.wf32(0x001f_4094, (st.f20 - f2) * 0.25 + f2);
        self.b46_t1878c4(st, 0x001f_4070)
    }

    /// 0x186d28 (ops 0x0b..0x0d): the bend 0x1f4090 with the twist f20 made a matrix (0x1f4130), the rest angles
    /// (+0x58 / +0x5c) another (0x1f4170); the frame data's rows (+0x10) = 0x1f4130's rows through 0x1f4170 (its
    /// +0x40 kept through 0x1f4090); the next op.
    fn b46_g2_t186d28(&mut self, st: &mut B46) -> bool {
        st.s0 = 0x001f_4070;
        self.ram.wf32(0x001f_4094, st.f20);
        self.f_121b64(0x001f_4090, 0x001f_4090);
        self.f_16ea48(0x001f_4130, 0x001f_4090);
        self.ram.wf32(0x001f_40a0, self.ram.rf32(st.s4 + 0x58));
        self.ram.wf32(0x001f_40a4, self.ram.rf32(st.s4 + 0x5c));
        self.ram.w32(0x001f_40a8, 0);
        self.ram.w32(0x001f_40ac, 0);
        self.f_121b64(0x001f_40a0, 0x001f_40a0);
        self.f_16ea48(0x001f_4170, 0x001f_40a0);
        let data = self.b46_g2_data(st);
        self.ram.copy(0x001f_4090, data + 0x40, 16);
        st.s0 = 0x001f_4170;
        self.b46_g2_mat(data + 0x10, 0x001f_4170, 0x001f_4130);
        self.ram.copy(data + 0x40, 0x001f_4090, 16);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x186e4c (ops 0x0b..0x0d, no bend): with op +1 0x80 the frame data's rows (+0x10) the matrix of the rest
    /// angles (+0x58 / +0x5c, 0x121b64 and 0x16ea48; its +0x40 kept through 0x1f4090); the next op.
    fn b46_g2_t186e4c(&mut self, st: &mut B46) -> bool {
        st.s1 = 0x001f_0000;
        if self.ram.r8(st.s3 + 1) & 0x80 == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        st.s1 = 0x001f_4070;
        self.ram.wf32(0x001f_40a0, self.ram.rf32(st.s4 + 0x58));
        self.ram.wf32(0x001f_40a4, self.ram.rf32(st.s4 + 0x5c));
        self.ram.w32(0x001f_40a8, 0);
        self.ram.w32(0x001f_40ac, 0);
        self.f_121b64(0x001f_40a0, 0x001f_40a0);
        st.s1 = 0x001f_4090;
        let data = self.b46_g2_data(st);
        self.ram.copy(0x001f_4090, data + 0x40, 16);
        st.s0 = data;
        self.f_16ea48(data + 0x10, 0x001f_40a0);
        st.s0 = data + 0x40;
        self.ram.copy(data + 0x40, 0x001f_4090, 16);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// The four vectors at `vecs` through the matrix `m` (x row0 + y row1 + z row2 + w row3) into `out`.
    fn b46_g2_mat(&mut self, out: u32, m: u32, vecs: u32) {
        let r: [[f32; 4]; 4] = std::array::from_fn(|i| self.ram.rv4(m + 0x10 * i as u32));
        for i in 0..4u32 {
            let v = self.ram.rv4(vecs + 0x10 * i);
            let o: [f32; 4] = std::array::from_fn(|c| ((r[0][c] * v[0] + r[1][c] * v[1]) + r[2][c] * v[2]) + r[3][c] * v[3]);
            self.ram.wv4(out + 0x10 * i, o);
        }
    }

    /// An angle (degrees) brought back into -180..180 by one turn (the program's two compares).
    fn b46_g2_wrap(f: f32) -> f32 {
        if f < -180.0 {
            f + 360.0
        } else if 180.0 < f {
            f - 360.0
        } else {
            f
        }
    }

    /// The program's normalize macro (VSQRT, VDIV): xyz x 1 / length, w 0 (a zero length gives the largest
    /// float as the VU does).
    fn b46_g2_unit(v: [f32; 4]) -> [f32; 4] {
        let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
        let q = if len == 0.0 { f32::MAX } else { super::ps2_div(1.0, len) };
        [v[0] * q, v[1] * q, v[2] * q, 0.0]
    }
    // ---- group G2: end

    // ---- group G3 (ops 0x12..0x22): begin
    /// The model's part map (the object's +0x10 +0x1c +0x28) as ops 0x20..0x22 read it from the object (frame +0x20).
    fn b46_g3_map(&self, st: &B46) -> u32 {
        let obj = self.ram.r32(st.sp + 0x20);
        self.ram.r32(self.ram.r32(self.ram.r32(obj + 0x10) + 0x1c) + 0x28)
    }

    /// The part `i` (a part map entry) of the object (frame +0x20): its record (+0x14, 0xb0 bytes).
    fn b46_g3_obj_part(&self, st: &B46, i: u32) -> u32 {
        let obj = self.ram.r32(st.sp + 0x20);
        i.wrapping_mul(0xb0).wrapping_add(self.ram.r32(obj + 0x14))
    }

    /// 0x188e84 (the tail of ops 0x20 / 0x22): the blend's time (+0x50) set to -1 (stopped), the next op.
    fn b46_g3_t188e84(&mut self, st: &mut B46) -> bool {
        self.ram.wf32(st.s4 + 0x50, -1.0);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x12 (0x1878f8): the part's +0x7c = the mapped part's +0x7c x op +4 (f23); unless op +8 and op
    /// +0xc are both 0, the part's direction and twist from the half-sum (x (op +8 + op +0xc) / 2) of the pitches of
    /// the part op +1 (0x1f40a0) and of the op's part (0x1f4090), capped at 180, with the twist f23 (0x189f58).
    pub(crate) fn b46_op_12(&mut self, st: &mut B46) -> bool {
        let p = self.b46_part(st);
        st.f23 = self.ram.rf32(p + 0x7c) * self.ram.rf32(st.s3 + 4);
        self.ram.wf32(st.s7 + 0x7c, st.f23);
        if self.ram.rf32(st.s3 + 8) == 0.0 && self.ram.rf32(st.s3 + 0xc) == 0.0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let b1 = self.ram.r8(st.s3 + 1) as u32;
        let m = self.ram.ri16(self.ram.r32(st.sp + 0x30).wrapping_add(b1 << 1)) as i32 as u32;
        st.s0 = 0xb0;
        let q = m.wrapping_mul(0xb0).wrapping_add(self.ram.r32(st.sp + 0x38));
        self.f_121ac4(0x001f_40a0, q + 0x70);
        let p = self.b46_part(st);
        self.f_121ac4(0x001f_4090, p + 0x70);
        let k = (self.ram.rf32(st.s3 + 8) + self.ram.rf32(st.s3 + 0xc)) * 0.5;
        let f2 = k * self.ram.rf32(0x001f_4090);
        self.ram.wf32(0x001f_4090, f2);
        let k = (self.ram.rf32(st.s3 + 8) + self.ram.rf32(st.s3 + 0xc)) * 0.5;
        let f0 = k * self.ram.rf32(0x001f_40a0);
        self.ram.wf32(0x001f_40a0, f0);
        let f2 = f2 + f0;
        self.ram.wf32(0x001f_4090, f2);
        if 180.0 < f2 {
            self.ram.wf32(0x001f_4090, 180.0);
        }
        self.ram.wf32(0x001f_4098, st.f23);
        let a0 = st.s7 + 0x70;
        self.b46_t189f58(st, a0)
    }

    /// 0x184630 op 0x13 (0x187a44): the direction between the matrices' origins of the op's part and the bone's
    /// own (bit 1 of op +1: from the bone to the part, else back), made unit, carried into the frame's motion
    /// matrix (a2 + a3 x 0x90: the matrix +8 times the rows at +0x10, transposed, 0x1f4130) as the part's +0x70;
    /// with bit 2 the half-way vector to the rest vector 0x1f6fb0.
    pub(crate) fn b46_op_13(&mut self, st: &mut B46) -> bool {
        let b1 = self.ram.r8(st.s3 + 1);
        let mats = self.ram.r32(st.sp + 0x24);
        let i = self.ram.ri16(st.s3 + 2) as i32 as u32;
        let m = self.ram.ri16(self.ram.r32(st.sp + 0x30).wrapping_add(i << 1)) as i32 as u32;
        let a3 = self.ram.r32(st.sp + 0x2c);
        let pm = (m << 6).wrapping_add(mats) + 0x30;
        let om = (a3 << 6).wrapping_add(mats) + 0x30;
        let (x, y) = if b1 & 1 != 0 { (pm, om) } else { (om, pm) };
        let (u, v) = (self.ram.rv4(x), self.ram.rv4(y));
        self.ram.wv4(0x001f_4090, [u[0] - v[0], u[1] - v[1], u[2] - v[2], u[3] - v[3]]);
        self.f_1d7400(0x001f_4090, 0x001f_4090, 0, 0.0);
        let a2 = self.ram.r32(st.sp + 0x28).wrapping_add(self.ram.r32(st.sp + 0x2c).wrapping_mul(0x90));
        let a1 = self.ram.r32(st.sp + 0x24).wrapping_add(self.ram.r32(a2 + 8) << 6);
        self.f_1d7370(0x001f_4130, a1, a2 + 0x10, 0.0);
        self.f_1d7438(0x001f_4130, 0x001f_4130, 0, 0.0);
        self.ram.wv4(0x001f_4160, [0.0, 0.0, 0.0, 1.0]);
        st.s0 = st.s7 + 0x70;
        self.f_1d7340(st.s0, 0x001f_4130, 0x001f_4090);
        if self.ram.r8(st.s3 + 1) & 2 != 0 {
            let (a, r) = (self.ram.rv4(st.s0), self.ram.rv4(0x001f_6fb0));
            self.ram.wv4(st.s0, [a[0] + r[0], a[1] + r[1], a[2] + r[2], a[3] + r[3]]);
            let v = self.ram.rv4(st.s7 + 0x70);
            self.ram.wv4(st.s7 + 0x70, v.map(|c| c * 0.5));
        }
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x14 (0x187bb0): a direction (0x1f4090) by op +1's bits (0x10 the bone's own vector +0x38 when
    /// it has one; 4 the difference 0x1f4520 - 0x1f4530; 0x40 that difference plus the vector 0x1f4760 + (bits 0..1)
    /// x 16, halved; else that vector alone) carried into the bone's matrix (bit 8: the map's fourth part's) times
    /// the matrix 0x1f4590, transposed (0x1f4130), made unit; the record of the model part (op +2 itself with bit
    /// 0x20, else the motion slot's part 0x16e44c) gets its (y, -z or z with bit 0x80) through 0x107370.
    pub(crate) fn b46_op_14(&mut self, st: &mut B46) -> bool {
        let b1 = self.ram.r8(st.s3 + 1);
        let own = self.ram.r32(st.s4 + 0x38);
        if b1 & 0x10 != 0 && own != 0 {
            self.ram.copy(0x001f_4090, own, 16);
        } else if b1 & 4 != 0 {
            let (a, b) = (self.ram.rv4(0x001f_4520), self.ram.rv4(0x001f_4530));
            self.ram.wv4(0x001f_4090, [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]);
        } else if b1 & 0x40 != 0 {
            let (a, b) = (self.ram.rv4(0x001f_4520), self.ram.rv4(0x001f_4530));
            self.ram.wv4(0x001f_4090, [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]);
            let k = ((self.ram.r8(st.s3 + 1) & 3) as u32) << 4;
            let (a, b) = (self.ram.rv4(0x001f_4090), self.ram.rv4(0x001f_4760 + k));
            self.ram.wv4(0x001f_4090, [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]);
            let v = self.ram.rv4(0x001f_4090);
            self.ram.wv4(0x001f_4090, v.map(|c| c * 0.5));
        } else {
            let k = ((self.ram.r8(st.s3 + 1) & 3) as u32) << 4;
            self.ram.copy(0x001f_4090, 0x001f_4760 + k, 16);
        }
        let b1 = self.ram.r8(st.s3 + 1);
        let m = if b1 & 8 != 0 {
            let v0 = self.ram.ri16(self.ram.r32(st.sp + 0x30) + 6) as i32 as u32;
            (v0 << 6).wrapping_add(self.ram.r32(st.sp + 0x24))
        } else {
            (self.ram.r32(st.sp + 0x2c) << 6).wrapping_add(self.ram.r32(st.sp + 0x24))
        };
        self.f_1d7370(0x001f_4130, 0x001f_4590, m, 0.0);
        self.f_1d7438(0x001f_4130, 0x001f_4130, 0, 0.0);
        st.s0 = 0x001f_4130;
        self.f_17b094(0x001f_4090, 0x001f_4130, 0x001f_4090);
        self.f_1d7400(0x001f_4090, 0x001f_4090, 0, 0.0);
        if self.ram.r8(st.s3 + 1) & 0x20 != 0 {
            st.s1 = self.ram.ri16(st.s3 + 2) as i32 as u32;
        } else {
            let obj = self.ram.r32(st.sp + 0x20);
            let i = self.ram.ri16(st.s3 + 2) as i32 as u32;
            st.s1 = self.f_16e44c(obj, i);
        }
        if (st.s1 as i32) < 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let obj = self.ram.r32(st.sp + 0x20);
        let parts = self.ram.r32(self.ram.r32(self.ram.r32(obj + 0x10) + 0x1c) + 8);
        let a0 = (st.s1 << 7).wrapping_add(parts);
        if a0 == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let f12 = if self.ram.r8(st.s3 + 1) & 0x80 != 0 { self.ram.rf32(0x001f_4098) } else { -self.ram.rf32(0x001f_4098) };
        let f13 = self.ram.rf32(0x001f_4094);
        self.f_107370(a0, f12, f13);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x15 (0x187e30): when the part is on (8), its twist +0x7c moved by op +0xc toward op +4 (flag
    /// 0x10) or op +8 (flag 0x20), the direction by the signs of op +4 / op +8; reaching the target sets it and
    /// clears the flag (0x30 / 0x20). A part that is off gives its twist to the bone's +0x1c.
    pub(crate) fn b46_op_15(&mut self, st: &mut B46) -> bool {
        let v1 = self.ram.r32(st.s7);
        if v1 & 8 == 0 {
            self.ram.wf32(st.s4 + 0x1c, self.ram.rf32(st.s7 + 0x7c));
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        if v1 & 0x30 == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let o4 = self.ram.rf32(st.s3 + 4);
        let (reached, target, mask) = if v1 & 0x10 != 0 {
            let down = if o4 < 0.0 {
                true
            } else if o4 != 0.0 {
                false
            } else {
                self.ram.rf32(st.s3 + 8) < 0.0
            };
            let f1 = self.ram.rf32(st.s7 + 0x7c);
            if down {
                let f1 = f1 - self.ram.rf32(st.s3 + 0xc);
                self.ram.wf32(st.s7 + 0x7c, f1);
                let f0 = self.ram.rf32(st.s3 + 4);
                (f1 <= f0, f0, 0xffff_ffcf)
            } else {
                let f1 = f1 + self.ram.rf32(st.s3 + 0xc);
                self.ram.wf32(st.s7 + 0x7c, f1);
                let f0 = self.ram.rf32(st.s3 + 4);
                (f0 <= f1, f0, 0xffff_ffcf)
            }
        } else {
            let o8 = self.ram.rf32(st.s3 + 8);
            let up = if o8 < 0.0 {
                true
            } else if o8 != 0.0 {
                false
            } else {
                self.ram.rf32(st.s3 + 4) < 0.0
            };
            let f1 = self.ram.rf32(st.s7 + 0x7c);
            if up {
                let f1 = f1 + self.ram.rf32(st.s3 + 0xc);
                self.ram.wf32(st.s7 + 0x7c, f1);
                let f0 = self.ram.rf32(st.s3 + 8);
                (f0 <= f1, f0, 0xffff_ffdf)
            } else {
                let f1 = f1 - self.ram.rf32(st.s3 + 0xc);
                self.ram.wf32(st.s7 + 0x7c, f1);
                let f0 = self.ram.rf32(st.s3 + 8);
                (f1 <= f0, f0, 0xffff_ffdf)
            }
        };
        if !reached {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        self.ram.wf32(st.s7 + 0x7c, target);
        let v0 = self.ram.r32(st.s7) & mask;
        st.s3 = st.s3.wrapping_add(0x10);
        self.ram.w32(st.s7, v0);
        true
    }

    /// 0x184630 op 0x18 (0x187f98): a random push every op +2 steps: while the bone's counter +0x10 runs it counts
    /// down; at 0 it restarts and the bone's +0x40 / +0x44 / +0x48 get a random -1..1 times op +4 / +8 / +0xc.
    pub(crate) fn b46_op_18(&mut self, st: &mut B46) -> bool {
        if self.ram.ri16(st.s4 + 0x10) != 0 {
            let v0 = self.ram.r16(st.s4 + 0x10).wrapping_sub(1);
            st.s3 = st.s3.wrapping_add(0x10);
            self.ram.w16(st.s4 + 0x10, v0);
            return true;
        }
        self.ram.w16(st.s4 + 0x10, self.ram.r16(st.s3 + 2));
        st.f21 = f32::from_bits(0x3000_0000);
        st.f20 = -1.0;
        for (k, o) in [(4u32, 0x40u32), (8, 0x44), (0xc, 0x48)] {
            let r = self.f_1ebc38() as i32 as f32;
            let f0 = ((r + r) * st.f21 + st.f20) * self.ram.rf32(st.s3 + k) + self.ram.rf32(st.s4 + o);
            self.ram.wf32(st.s4 + o, f0);
        }
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x19 (0x188064): the bone's half-word field op +2 (0x2056d0's table: +8..+0x12, +0x30..+0x36,
    /// +0x64..+0x6e) set to a random value from op +4 to op +8, plus op +0xc (truncated).
    pub(crate) fn b46_op_19(&mut self, st: &mut B46) -> bool {
        const OFF: [u32; 16] = [8, 0xa, 0xc, 0xe, 0x10, 0x12, 0x30, 0x32, 0x34, 0x36, 0x64, 0x66, 0x68, 0x6a, 0x6c, 0x6e];
        let v1 = self.ram.ri16(st.s3 + 2) as i32 as u32;
        if v1 < 16 {
            let f0 = self.b46_g3_rand_range(st);
            self.ram.w16(st.s4 + OFF[v1 as usize], f0 as i32 as u16);
        }
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x1a (0x18858c): the bone's float field op +2 (0x205710's table: +0x14..+0x2c) set to a random
    /// value from op +4 to op +8, plus op +0xc.
    pub(crate) fn b46_op_1a(&mut self, st: &mut B46) -> bool {
        let v1 = self.ram.ri16(st.s3 + 2) as i32 as u32;
        if v1 < 7 {
            let f0 = self.b46_g3_rand_range(st);
            self.ram.wf32(st.s4 + 0x14 + 4 * v1, f0);
        }
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// Ops 0x19 / 0x1a's value: (op +8 - op +4) x rand x 2^-31 + op +4 + op +0xc.
    fn b46_g3_rand_range(&mut self, st: &B46) -> f32 {
        let r = self.f_1ebc38() as i32 as f32;
        let f2 = self.ram.rf32(st.s3 + 4);
        let f0 = (self.ram.rf32(st.s3 + 8) - f2) * r;
        let f0 = f0 * f32::from_bits(0x3000_0000) + f2;
        f0 + self.ram.rf32(st.s3 + 0xc)
    }

    /// 0x184630 op 0x20 (0x1887ac): with the bone's shape table (+0x38) and its blend running (+0x50 >= 0, stepped
    /// by +0x58 up to +0x54, 0x17bd88), the 13 face parts (map +0xb4..) blended toward the shape +0x34's (0x17bdb0
    /// by +0x50 / +0x54), or set to it when the blend ends (0x17bd20, then the blend stopped, 0x188e84); with flag
    /// 0x80000 the parts listed at 0x1f7460 (number - 0x5a, in order) are left out.
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // the program branches on the compare (NaN included)
    pub(crate) fn b46_op_20(&mut self, st: &mut B46) -> bool {
        st.s2 = self.ram.r32(st.s4 + 0x38);
        if st.s2 == 0 || !(0.0 <= self.ram.rf32(st.s4 + 0x50)) {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let f12 = self.ram.rf32(st.s4 + 0x54);
        let f13 = self.ram.rf32(st.s4 + 0x58);
        let done = self.f_17bd88(st.s4 + 0x50, f12, f13) != 0;
        st.s1 = 0;
        if !done {
            st.f20 = self.ram.rf32(st.s4 + 0x50) / self.ram.rf32(st.s4 + 0x54);
        }
        st.s0 = 0;
        st.fp = 0xb0;
        st.s6 = 0xd;
        st.s5 = 0x30;
        while (st.s0 as i32) < 0xd {
            let skip = self.ram.r32(st.s4 + 4) & 0x8_0000 != 0 && st.s0.wrapping_add(0x5a) == self.ram.ri16(0x001f_7460 + (st.s1 << 1)) as i32 as u32;
            if skip {
                st.s1 = st.s1.wrapping_add(1);
            } else {
                let map = self.b46_g3_map(st);
                let m = self.ram.ri16(map.wrapping_add(st.s0 << 1) + 0xb4) as i32 as u32;
                let a0 = self.b46_g3_obj_part(st, m);
                let shape = self.ram.ri16(st.s4 + 0x34) as i32 as u32;
                let a1 = shape.wrapping_mul(0xd).wrapping_add(st.s0).wrapping_mul(0x30).wrapping_add(st.s2);
                if done {
                    self.f_17bd20(a0, a1);
                } else {
                    self.f_17bdb0(a0, a1, st.f20);
                }
            }
            st.s0 = st.s0.wrapping_add(1);
        }
        if done {
            return self.b46_g3_t188e84(st);
        }
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x21 (0x188940): with flag 0x80000 and the bone's shape table (+0x38), the face parts listed at
    /// 0x1f7460 (number - 0x5a) moved toward a shape: with flag 0x400000 a quarter of the way to the shape +0x6a
    /// each step; else the shape sequence (+0x60, 16 bytes a step: +0x66 steps, +0x68 the current, +0x40..+0x4c its
    /// time, length, speed and shape, +0x6c a random shape offset, +0x6e the shape) stepped (0x17bd88): moved by
    /// 1 / (time left) (0x17be34), or set (0x17bd20) and the next step loaded (a new random offset), the sequence's
    /// end stopping it (+0x40 = -1, +0x66 = 0, flag 0x80000 cleared unless +0x36).
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // the program branches on the compare (NaN included)
    pub(crate) fn b46_op_21(&mut self, st: &mut B46) -> bool {
        st.s5 = self.ram.r32(st.s4 + 0x38);
        let v1 = self.ram.r32(st.s4 + 4);
        st.fp = self.ram.r32(st.s4 + 0x60);
        if v1 & 0x8_0000 == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        if v1 & 0x40_0000 != 0 {
            st.s2 = 0;
            if st.s5 == 0 {
                st.s3 = st.s3.wrapping_add(0x10);
                return true;
            }
            st.s1 = self.ram.ri16(st.s4 + 0x6a) as i32 as u32;
            st.s0 = 0;
            let t1 = st.s1.wrapping_mul(0xd);
            let a2 = 0x001f_4090;
            while (st.s0 as i32) < 0xd {
                if st.s0.wrapping_add(0x5a) != self.ram.ri16(0x001f_7460 + (st.s2 << 1)) as i32 as u32 {
                    st.s0 = st.s0.wrapping_add(1);
                    continue;
                }
                let map = self.b46_g3_map(st);
                let a1 = self.ram.ri16(map.wrapping_add(st.s0 << 1) + 0xb4) as i32 as u32;
                let src = t1.wrapping_add(st.s0).wrapping_mul(0x30).wrapping_add(st.s5);
                for (so, po) in [(0u32, 0x70u32), (0x20, 0x60), (0x10, 0x50)] {
                    let part = self.b46_g3_obj_part(st, a1) + po;
                    let (s, p) = (self.ram.rv4(src + so), self.ram.rv4(part));
                    self.ram.wv4(a2, [s[0] - p[0], s[1] - p[1], s[2] - p[2], s[3] - p[3]]);
                    let d = self.ram.rv4(a2).map(|c| c * 0.25);
                    self.ram.wv4(a2, d);
                    let part = self.b46_g3_obj_part(st, a1) + po;
                    let (p, d) = (self.ram.rv4(part), self.ram.rv4(a2));
                    self.ram.wv4(part, [p[0] + d[0], p[1] + d[1], p[2] + d[2], p[3] + d[3]]);
                }
                st.s2 = st.s2.wrapping_add(1);
                st.s0 = st.s0.wrapping_add(1);
            }
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        if st.s5 == 0 || st.fp == 0 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let v1 = self.ram.ri16(st.s4 + 0x66);
        if v1 == 0 || self.ram.ri16(st.s4 + 0x68) >= v1 {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let f1 = self.ram.rf32(st.s4 + 0x40);
        if !(0.0 <= f1) {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        st.f20 = self.ram.rf32(st.s4 + 0x44) - f1;
        let f0 = self.ram.rf32(st.s4 + 0x4c);
        if f0 < 0.0 {
            st.s1 = self.ram.ri16(st.s4 + 0x6e) as i32 as u32;
        } else {
            let v0 = self.ram.r32(st.s4 + 4);
            st.s1 = (f0 as i32) as u32;
            if v0 & 0x100_0000 != 0 {
                let k = (self.ram.ri16(st.s4 + 0x68) as i32 as u32) << 4;
                if 0.0 < self.ram.rf32(k.wrapping_add(st.fp)) {
                    st.s1 = st.s1.wrapping_add(self.ram.ri16(st.s4 + 0x6c) as i32 as u32);
                }
            }
            if (st.s1 as i32) >= 0x10 {
                st.s1 = st.s1.wrapping_sub(0x10);
            }
        }
        let f12 = self.ram.rf32(st.s4 + 0x44);
        let f13 = self.ram.rf32(st.s4 + 0x48);
        let done = self.f_17bd88(st.s4 + 0x40, f12, f13) != 0;
        st.s2 = 0;
        st.s0 = 0;
        if done {
            st.s6 = st.s1.wrapping_mul(0xd);
            while (st.s0 as i32) < 0xd {
                if st.s0.wrapping_add(0x5a) == self.ram.ri16(0x001f_7460 + (st.s2 << 1)) as i32 as u32 {
                    let map = self.b46_g3_map(st);
                    let a1 = self.ram.ri16(map.wrapping_add(st.s0 << 1) + 0xb4) as i32 as u32;
                    let a0 = self.b46_g3_obj_part(st, a1);
                    let a1 = st.s6.wrapping_add(st.s0).wrapping_mul(0x30).wrapping_add(st.s5);
                    self.f_17bd20(a0, a1);
                    st.s2 = st.s2.wrapping_add(1);
                }
                st.s0 = st.s0.wrapping_add(1);
            }
            let v0 = self.ram.r16(st.s4 + 0x68).wrapping_add(1);
            self.ram.w16(st.s4 + 0x68, v0);
            self.ram.w16(st.s4 + 0x6e, st.s1 as u16);
            if (v0 as i16) < self.ram.ri16(st.s4 + 0x66) {
                let r = self.f_1ebc38() & 3;
                self.ram.w16(st.s4 + 0x6c, r as u16);
                let k = (self.ram.ri16(st.s4 + 0x68) as i32 as u32) << 4;
                self.ram.copy(st.s4 + 0x40, k.wrapping_add(st.fp), 16);
                st.s3 = st.s3.wrapping_add(0x10);
                self.ram.w32(st.s4 + 0x40, 0);
                return true;
            }
            self.ram.w16(st.s4 + 0x66, 0);
            self.ram.wf32(st.s4 + 0x40, -1.0);
            if self.ram.ri16(st.s4 + 0x36) == 0 {
                st.s3 = st.s3.wrapping_add(0x10);
                return true;
            }
            let v0 = self.ram.r32(st.s4 + 4) & 0xfff7_ffff;
            st.s3 = st.s3.wrapping_add(0x10);
            self.ram.w32(st.s4 + 4, v0);
            return true;
        }
        st.fp = 0xb0;
        st.s1 = st.s1.wrapping_mul(0xd);
        st.s6 = 0x30;
        while (st.s0 as i32) < 0xd {
            if st.s0.wrapping_add(0x5a) == self.ram.ri16(0x001f_7460 + (st.s2 << 1)) as i32 as u32 {
                let map = self.b46_g3_map(st);
                let a1 = self.ram.ri16(map.wrapping_add(st.s0 << 1) + 0xb4) as i32 as u32;
                let a0 = self.b46_g3_obj_part(st, a1);
                let a1 = st.s1.wrapping_add(st.s0).wrapping_mul(0x30).wrapping_add(st.s5);
                self.f_17be34(a0, a1, st.f20);
                st.s2 = st.s2.wrapping_add(1);
            }
            st.s0 = st.s0.wrapping_add(1);
        }
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x22 (0x188dc8): as op 0x20 for op +1 consecutive parts from the op's part index (through the
    /// map) and no left-out list: blended toward the shape +0x34's (0x17bdb0) or set to it when the blend ends
    /// (0x17bd20, the blend stopped, 0x188e84).
    #[allow(clippy::neg_cmp_op_on_partial_ord)] // the program branches on the compare (NaN included)
    pub(crate) fn b46_op_22(&mut self, st: &mut B46) -> bool {
        st.s1 = self.ram.r32(st.s4 + 0x38);
        if st.s1 == 0 || !(0.0 <= self.ram.rf32(st.s4 + 0x50)) {
            st.s3 = st.s3.wrapping_add(0x10);
            return true;
        }
        let f12 = self.ram.rf32(st.s4 + 0x54);
        let f13 = self.ram.rf32(st.s4 + 0x58);
        let done = self.f_17bd88(st.s4 + 0x50, f12, f13) != 0;
        if !done {
            st.f20 = self.ram.rf32(st.s4 + 0x50) / self.ram.rf32(st.s4 + 0x54);
        }
        st.s0 = 0;
        if self.ram.r8(st.s3 + 1) != 0 {
            st.s6 = 0xb0;
            st.s5 = 0xd;
            st.s2 = 0x30;
            loop {
                let map = self.b46_g3_map(st);
                let i = (self.ram.ri16(st.s3 + 2) as i32 as u32).wrapping_add(st.s0);
                let m = self.ram.ri16(map.wrapping_add(i << 1)) as i32 as u32;
                let a0 = self.b46_g3_obj_part(st, m);
                let shape = self.ram.ri16(st.s4 + 0x34) as i32 as u32;
                let a1 = shape.wrapping_mul(0xd).wrapping_add(st.s0).wrapping_mul(0x30).wrapping_add(st.s1);
                if done {
                    self.f_17bd20(a0, a1);
                } else {
                    self.f_17bdb0(a0, a1, st.f20);
                }
                st.s0 = st.s0.wrapping_add(1);
                if (st.s0 as i32) >= self.ram.r8(st.s3 + 1) as i32 {
                    break;
                }
            }
        }
        if done {
            return self.b46_g3_t188e84(st);
        }
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }
    // ---- group G3: end

    // ---- group G4 (ops 0x30..0xc3): begin

    /// A double constant of the program's data (0x2057xx) as its bits.
    fn b46_g4_k(&self, a: u32) -> u64 {
        self.ram.r64(a)
    }

    /// The soft-double absolute value the ops compute (`__extendsfdf2`, compared with 0 by `__cmpdf2`, `0 - x` by
    /// `__subdf3` when negative), back to a float (`__truncdfsf2`). The double's low word is kept as s0 (the
    /// program holds the whole double there).
    fn b46_g4_dabs(&mut self, st: &mut B46, f: f32) -> f32 {
        let mut s0 = self.f_1ea918(f);
        if (self.f_1e9a78(s0, 0) as i32) < 0 {
            s0 = self.f_1e94e8(0, s0);
        }
        st.s0 = s0 as u32;
        self.f_1e9d20(s0)
    }

    /// `0 - double(f12) x the constant at k` as the program's doubles compute it.
    fn b46_g4_neg_scaled(&mut self, f12: f32, k: u32) -> u64 {
        let v = self.f_1ea918(f12);
        let c = self.b46_g4_k(k);
        let v = self.f_1e9550(v, c);
        self.f_1e94e8(0, v)
    }

    /// float(double(f12) x the constant at k).
    fn b46_g4_scaled(&mut self, f12: f32, k: u32) -> f32 {
        let v = self.f_1ea918(f12);
        let c = self.b46_g4_k(k);
        let v = self.f_1e9550(v, c);
        self.f_1e9d20(v)
    }

    /// 0x18a0cc (the tail of op 0xc3 several ops share): f0 into the part's +0x58, the next op.
    fn b46_g4_t18a0cc(&mut self, st: &mut B46, f0: f32) -> bool {
        self.ram.wf32(st.s7 + 0x58, f0);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x18a0c0 (a shared tail): the double v0 made a float into the part's +0x58, the next op.
    fn b46_g4_t18a0c0(&mut self, st: &mut B46, v0: u64) -> bool {
        let f0 = self.f_1e9d20(v0);
        self.b46_g4_t18a0cc(st, f0)
    }

    /// 0x18a0a4 (a shared tail, entered with s0 = 0x1f4070): the part's +0x58 = s0's +0x18 x 0x2057e8's constant,
    /// the next op.
    fn b46_g4_t18a0a4(&mut self, st: &mut B46, s0: u32) -> bool {
        let v = self.f_1ea918(self.ram.rf32(s0 + 0x18));
        let c = self.b46_g4_k(0x0020_57e8);
        let v = self.f_1e9550(v, c);
        self.b46_g4_t18a0c0(st, v)
    }

    /// 0x18938c (the tail of op 0x82, op 0x42 shares it): the op pointer advanced, the part's +0x50 = f12 x
    /// 0x205750's constant, the next op.
    fn b46_g4_t18938c(&mut self, st: &mut B46, f12: f32) -> bool {
        st.s3 = st.s3.wrapping_add(0x10);
        let f0 = self.b46_g4_scaled(f12, 0x0020_5750);
        self.ram.wf32(st.s7 + 0x50, f0);
        true
    }

    /// Ops 0x30 / 0x31's common start (0x188f20 / 0x189030): the frame data's record of the bone (a2 + a3 x 0x90)
    /// gives 0x1f4130 = its matrix (+0x10) x its parent's matrix (a1 + record +8 x 0x40), made a 4x4 with 0x1f4160
    /// = (0, 0, 0, 1) (vf0) and transposed into 0x1f4170; 0x1f4090 = the rest direction 0x1f6fb0 through 0x1f4130
    /// x op +0xc, its y (0x1f4094) + op +8, carried back through 0x1f4170 and made unit.
    fn b46_g4_rest_dir(&mut self, st: &mut B46) {
        let sp = st.sp;
        let rec = self.ram.r32(sp + 0x28).wrapping_add(self.ram.r32(sp + 0x2c).wrapping_mul(0x90));
        let a1 = self.ram.r32(sp + 0x24).wrapping_add(self.ram.r32(rec + 8) << 6);
        self.f_1d7370(0x001f_4130, a1, rec + 0x10, 0.0);
        self.ram.wv4(0x001f_4160, [0.0, 0.0, 0.0, 1.0]);
        st.s2 = 0x001f_0000;
        self.f_1d7438(0x001f_4170, 0x001f_4130, rec + 0x10, 0.0);
        st.s1 = 0x001f_0000;
        self.f_17b094(0x001f_4090, 0x001f_4130, 0x001f_6fb0);
        let f12 = self.ram.rf32(st.s3 + 0xc);
        self.f_1d75a0(0x001f_4090, 0x001f_4090, 0x001f_6fb0, f12);
        st.s0 = 0x001f_4070;
        let f0 = self.ram.rf32(0x001f_4094) + self.ram.rf32(st.s3 + 8);
        self.ram.wf32(0x001f_4094, f0);
        self.f_1d7340(0x001f_4090, 0x001f_4170, 0x001f_4090);
        self.f_1d7400(0x001f_4090, 0x001f_4090, 0x001f_4090, f12);
    }

    /// The part's +0x54 eased by 1/8 toward -f20 x op +4 (its double plus the step's), the next op (0x188fe8 /
    /// 0x189100).
    fn b46_g4_ease_54(&mut self, st: &mut B46) -> bool {
        let s0 = self.f_1ea918(self.ram.rf32(st.s7 + 0x54));
        st.s0 = s0 as u32;
        let f1 = -st.f20 * self.ram.rf32(st.s3 + 4) - self.ram.rf32(st.s7 + 0x54);
        let v = self.f_1ea918(f1 * 0.125);
        let v = self.f_1e9490(s0, v);
        self.b46_t18a030(st, v)
    }

    /// 0x184630 op 0x30 (0x188f20): the rest direction through the bone's frame (`b46_g4_rest_dir`); f20 = (its y
    /// - 1) x gp - 0x7cf0; the part's +0x54 eased by 1/8 toward -f20 x op +4.
    pub(crate) fn b46_op_30(&mut self, st: &mut B46) -> bool {
        self.b46_g4_rest_dir(st);
        st.f20 = (self.ram.rf32(0x001f_4094) - 1.0) * gpf(&self.ram, 0x7cf0);
        self.b46_g4_ease_54(st)
    }

    /// 0x184630 op 0x31 (0x189030): as op 0x30 with f20 = its y x gp - 0x7cec when the y is negative; else the
    /// part's +0x54 eased by 1/8 toward 0.
    pub(crate) fn b46_op_31(&mut self, st: &mut B46) -> bool {
        self.b46_g4_rest_dir(st);
        let f1 = self.ram.rf32(0x001f_4094);
        if f1 < 0.0 {
            st.f20 = f1 * gpf(&self.ram, 0x7cec);
            return self.b46_g4_ease_54(st);
        }
        let s0 = self.f_1ea918(self.ram.rf32(st.s7 + 0x54));
        st.s0 = s0 as u32;
        let f12 = -self.ram.rf32(st.s7 + 0x54) * 0.125;
        let v = self.f_1ea918(f12);
        let v = self.f_1e9490(s0, v);
        self.b46_t18a030(st, v)
    }

    /// Ops 0x40..0x42's sum: the part's twist (+0x7c) x op +4 + the header's bend f25 x 90 x op +8 + f24 x 90 x op
    /// +0xc (f24 / f25 left by the header for this part index).
    fn b46_g4_bend(&mut self, st: &mut B46) -> f32 {
        let p = self.b46_part(st);
        let mut f2 = self.ram.rf32(p + 0x7c) * self.ram.rf32(st.s3 + 4);
        let f0 = st.f25 * 90.0 * self.ram.rf32(st.s3 + 8);
        f2 += f0;
        let f12 = st.f24 * 90.0 * self.ram.rf32(st.s3 + 0xc);
        f2 + f12
    }

    /// 0x184630 op 0x40 (0x189184): the part's +0x54 = -(the bend sum, `b46_g4_bend`) x 0x205730's constant.
    pub(crate) fn b46_op_40(&mut self, st: &mut B46) -> bool {
        let f12 = self.b46_g4_bend(st);
        let v = self.b46_g4_neg_scaled(f12, 0x0020_5730);
        self.b46_t18a030(st, v)
    }

    /// 0x184630 op 0x41 (0x189210): the part's +0x58 = -(the bend sum) x 0x205738's constant.
    pub(crate) fn b46_op_41(&mut self, st: &mut B46) -> bool {
        let f12 = self.b46_g4_bend(st);
        let v = self.b46_g4_neg_scaled(f12, 0x0020_5738);
        self.b46_g4_t18a0c0(st, v)
    }

    /// 0x184630 op 0x42 (0x18929c): the part's +0x50 = the bend sum x 0x205750's constant (0x18938c).
    pub(crate) fn b46_op_42(&mut self, st: &mut B46) -> bool {
        let f12 = self.b46_g4_bend(st);
        self.b46_g4_t18938c(st, f12)
    }

    /// 0x184630 op 0x80 (0x1892fc): the part's +0x54 = -(the pitch 0x1f4070 x op +4) x 0x205740's constant.
    pub(crate) fn b46_op_80(&mut self, st: &mut B46) -> bool {
        let f12 = self.ram.rf32(0x001f_4070) * self.ram.rf32(st.s3 + 4);
        let v = self.b46_g4_neg_scaled(f12, 0x0020_5740);
        self.b46_t18a030(st, v)
    }

    /// 0x184630 op 0x81 (0x18933c): the part's +0x58 = -(the pitch x op +4) x 0x205748's constant.
    pub(crate) fn b46_op_81(&mut self, st: &mut B46) -> bool {
        let f12 = self.ram.rf32(0x001f_4070) * self.ram.rf32(st.s3 + 4);
        let v = self.b46_g4_neg_scaled(f12, 0x0020_5748);
        self.b46_g4_t18a0c0(st, v)
    }

    /// 0x184630 op 0x82 (0x18937c): the part's +0x50 = the pitch x op +4 x 0x205750's constant.
    pub(crate) fn b46_op_82(&mut self, st: &mut B46) -> bool {
        let f12 = self.ram.rf32(0x001f_4070) * self.ram.rf32(st.s3 + 4);
        self.b46_g4_t18938c(st, f12)
    }

    /// Ops 0x83..0x85's value: f20 = the pitch x op +4 x the constant k0; kept when within op +8 x k1 (above it,
    /// when negative) or op +8 x k2 (below it, when not), else f20 = op +8 x k3 (the doubles compared by
    /// `__cmpdf2`).
    fn b46_g4_limited(&mut self, st: &mut B46, k: [u32; 4]) -> f32 {
        let f12 = self.ram.rf32(0x001f_4070) * self.ram.rf32(st.s3 + 4);
        st.f20 = self.b46_g4_scaled(f12, k[0]);
        let neg = st.f20 < 0.0;
        let s0 = self.f_1ea918(st.f20);
        st.s0 = s0 as u32;
        let lim = self.f_1ea918(self.ram.rf32(st.s3 + 8));
        let c = self.b46_g4_k(if neg { k[1] } else { k[2] });
        let lim = self.f_1e9550(lim, c);
        let r = self.f_1e9a78(s0, lim) as i32;
        let inside = if neg { r > 0 } else { r < 0 };
        if !inside {
            st.f20 = self.b46_g4_scaled(self.ram.rf32(st.s3 + 8), k[3]);
        }
        st.f20
    }

    /// 0x184630 op 0x83 (0x1893bc): the part's +0x54 = -(the pitch x op +4 x 0x205758's constant, limited by op +8
    /// x 0x205760 / 0x205768's, else op +8 x 0x205770's).
    pub(crate) fn b46_op_83(&mut self, st: &mut B46) -> bool {
        let f20 = self.b46_g4_limited(st, [0x0020_5758, 0x0020_5760, 0x0020_5768, 0x0020_5770]);
        self.ram.wf32(st.s7 + 0x54, -f20);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0x84 (0x1894cc): the part's +0x58 = -(the limited pitch value, constants 0x205778..0x205790).
    pub(crate) fn b46_op_84(&mut self, st: &mut B46) -> bool {
        let f20 = self.b46_g4_limited(st, [0x0020_5778, 0x0020_5780, 0x0020_5788, 0x0020_5790]);
        self.b46_g4_t18a0cc(st, -f20)
    }

    /// 0x184630 op 0x85 (0x1895d8): the part's +0x50 = the limited pitch value (constants 0x205798..0x2057b0).
    pub(crate) fn b46_op_85(&mut self, st: &mut B46) -> bool {
        let f20 = self.b46_g4_limited(st, [0x0020_5798, 0x0020_57a0, 0x0020_57a8, 0x0020_57b0]);
        self.ram.wf32(st.s7 + 0x50, f20);
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// Op 0x90's fold of the part's twist (+0x7c, its absolute value, past 90 folded to 180 - it): k - it / 90.
    fn b46_g4_twist_fold(&mut self, st: &mut B46, k: f32) -> f32 {
        let p = self.b46_part(st);
        let mut f23 = self.b46_g4_dabs(st, self.ram.rf32(p + 0x7c));
        if 90.0 < f23 {
            f23 = 180.0 - f23;
        }
        k - f23 / 90.0
    }

    /// 0x184630 op 0x90 (0x1896e4): the part swung by the angles of its own direction (0x1f4090, 0x121ac4):
    /// - op +1 bit 0x80, once per bone (record flag 0x200000): the rest direction 0x1f6fb0 through the frame
    ///   record's matrix (a2 + a3 x 0x90, +0x10) gives the record's reference angles (+0x58 / +0x5c, by 0x121ac4
    ///   into 0x1f40a0);
    /// - f20 = the pitch 0x1f4070 x 1, 1.25, 1.5 or 2 by op +1 bits 0xc;
    /// - by op +1 bits 0x70: 0: the pitch 0x1f4090 = f20 x op +4 x (the heading folded to +-90) / 90 and the
    ///   heading 0x1f4094 = +-op +8 by the heading's sign; 0x10 / 0x20: the twist's fold (gp - 0x7ce8 / gp -
    ///   0x7ce4), the heading from |op +0xc| (0x10: turned by 180 when op +0xc >= 0) or turned by 90 by op +8's
    ///   sign (0x20) when the old heading is past 90, the pitch = f20 x op +4 (or |op +8| in doubles for 0x20 past
    ///   90) x the fold x (1 - the old heading / 90, or 1 - (180 - it) / 90 past 90); other values: no change;
    /// - then with op +1 bit 0x80 the frame record's matrix rebuilt from the new angles and the reference ones
    ///   (0x121b64 / 0x16ea48 of 0x1f4090 and 0x1f40a0 into 0x1f4130 / 0x1f4170; the record's +0x10 rows =
    ///   0x1f4130's rows through 0x1f4170, its +0x40 kept), else the part's direction from the angles (0x189f50).
    pub(crate) fn b46_op_90(&mut self, st: &mut B46) -> bool {
        let sp = st.sp;
        if self.ram.r8(st.s3 + 1) & 0x80 != 0 && self.ram.r32(st.s4 + 4) & 0x20_0000 == 0 {
            let rec = self.ram.r32(sp + 0x28).wrapping_add(self.ram.r32(sp + 0x2c).wrapping_mul(0x90));
            self.f_17b094(0x001f_40a0, rec + 0x10, 0x001f_6fb0);
            self.f_121ac4(0x001f_40a0, 0x001f_40a0);
            self.ram.wf32(st.s4 + 0x58, self.ram.rf32(0x001f_40a0));
            self.ram.wf32(st.s4 + 0x5c, self.ram.rf32(0x001f_40a4));
            self.ram.w32(st.s4 + 4, self.ram.r32(st.s4 + 4) | 0x20_0000);
        }
        let pitch = self.ram.rf32(0x001f_4070);
        st.f20 = match self.ram.r8(st.s3 + 1) & 0xc {
            8 => pitch * 1.5,
            4 => pitch * 1.25,
            0xc => pitch + pitch,
            _ => pitch,
        };
        self.f_121ac4(0x001f_4090, st.s7 + 0x70);
        let kind = self.ram.r8(st.s3 + 1) & 0x70;
        if kind == 0 {
            let f1 = self.ram.rf32(0x001f_4074);
            let f0 = if f1 < 0.0 {
                st.f22 = if f1 < -90.0 { f1 + 180.0 } else { -self.ram.rf32(0x001f_4074) };
                -self.ram.rf32(st.s3 + 8)
            } else {
                st.f22 = if 90.0 < f1 { 180.0 - f1 } else { self.ram.rf32(0x001f_4074) };
                self.ram.rf32(st.s3 + 8)
            };
            self.ram.wf32(0x001f_4094, f0);
            let f1 = st.f20 * self.ram.rf32(st.s3 + 4);
            let f0 = st.f22 / 90.0;
            self.ram.wf32(0x001f_4090, f1 * f0);
        } else if kind == 0x10 || kind == 0x20 {
            let k = gpf(&self.ram, if kind == 0x10 { 0x7ce8 } else { 0x7ce4 });
            st.f23 = self.b46_g4_twist_fold(st, k);
            st.f21 = self.b46_g4_dabs(st, self.ram.rf32(st.s3 + 0xc));
            if 180.0 < st.f21 {
                st.f21 += -360.0;
            }
            st.f22 = self.b46_g4_dabs(st, self.ram.rf32(0x001f_4074));
            let past = 90.0 < st.f22;
            if !past {
                // 0x189e08
                self.ram.wf32(0x001f_4094, st.f21);
                st.f22 = 1.0 - st.f22 / 90.0;
                let f0 = self.ram.rf32(st.s3 + 4);
                let v = st.f20 * f0 * st.f23 * st.f22;
                self.ram.wf32(0x001f_4090, v);
            } else if kind == 0x10 {
                if 0.0 <= self.ram.rf32(st.s3 + 0xc) {
                    st.f21 += 180.0;
                    if 180.0 < st.f21 {
                        st.f21 -= 360.0;
                    }
                }
                self.ram.wf32(0x001f_4094, st.f21);
                st.f22 = 1.0 - (180.0 - st.f22) / 90.0;
                let f0 = self.ram.rf32(st.s3 + 8);
                let v = st.f20 * f0 * st.f23 * st.f22;
                self.ram.wf32(0x001f_4090, v);
            } else {
                if self.ram.rf32(st.s3 + 8) < 0.0 {
                    st.f21 -= 90.0;
                    if st.f21 < -180.0 {
                        st.f21 += 360.0;
                    }
                } else {
                    st.f21 += 90.0;
                    if 180.0 < st.f21 {
                        st.f21 -= 360.0;
                    }
                }
                self.ram.wf32(0x001f_4094, st.f21);
                st.f22 = 1.0 - (180.0 - st.f22) / 90.0;
                st.s2 = 0x001f_4070;
                let s1 = self.f_1ea918(st.f20);
                st.s1 = s1 as u32;
                let mut s0 = self.f_1ea918(self.ram.rf32(st.s3 + 8));
                if (self.f_1e9a78(s0, 0) as i32) < 0 {
                    s0 = self.f_1e94e8(0, s0);
                }
                let s0 = self.f_1e9550(s1, s0);
                let v = self.f_1ea918(st.f23);
                let s0 = self.f_1e9550(s0, v);
                let v = self.f_1ea918(st.f22);
                let v = self.f_1e9550(s0, v);
                st.s0 = v as u32;
                let f0 = self.f_1e9d20(v);
                self.ram.wf32(st.s2 + 0x20, f0);
            }
        }
        self.b46_g4_90_end(st)
    }

    /// Op 0x90's end (0x189e44): see `b46_op_90`.
    fn b46_g4_90_end(&mut self, st: &mut B46) -> bool {
        st.s1 = 0x001f_0000;
        if self.ram.r8(st.s3 + 1) & 0x80 == 0 {
            return self.b46_t189f58(st, st.s7 + 0x70);
        }
        self.f_121b64(0x001f_4090, 0x001f_4090);
        st.s2 = 0x001f_0000;
        self.f_16ea48(0x001f_4130, 0x001f_4090);
        self.ram.wf32(0x001f_40a0, self.ram.rf32(st.s4 + 0x58));
        self.ram.wf32(0x001f_40a4, self.ram.rf32(st.s4 + 0x5c));
        self.ram.w32(0x001f_40a8, 0);
        self.ram.w32(0x001f_40ac, 0);
        self.f_121b64(0x001f_40a0, 0x001f_40a0);
        self.f_16ea48(0x001f_4170, 0x001f_40a0);
        let sp = st.sp;
        let rec = self.ram.r32(sp + 0x28).wrapping_add(self.ram.r32(sp + 0x2c).wrapping_mul(0x90));
        self.ram.copy(0x001f_4090, rec + 0x40, 16);
        for k in 0..4u32 {
            self.f_1d7340(rec + 0x10 + 0x10 * k, 0x001f_4170, 0x001f_4130 + 0x10 * k);
        }
        self.ram.copy(rec + 0x40, 0x001f_4090, 16);
        st.s0 = 0x001f_4170;
        st.s1 = 0x001f_4090;
        st.s2 = 0x001f_4130;
        st.s3 = st.s3.wrapping_add(0x10);
        true
    }

    /// 0x184630 op 0xc0 (0x189f70): the part's +0x54 = the length 0x1f4084 x 0x2057b8's constant, +0x58 by 0x18a0a4.
    pub(crate) fn b46_op_c0(&mut self, st: &mut B46) -> bool {
        st.s0 = 0x001f_4070;
        let f0 = self.b46_g4_scaled(self.ram.rf32(st.s0 + 0x14), 0x0020_57b8);
        self.ram.wf32(st.s7 + 0x54, f0);
        self.b46_g4_t18a0a4(st, st.s0)
    }

    /// 0x184630 op 0xc1 (0x189fa8): the part's +0x50 = 0x1f4080 x 0x2057c0's constant, +0x58 by 0x18a0a4.
    pub(crate) fn b46_op_c1(&mut self, st: &mut B46) -> bool {
        st.s0 = 0x001f_4070;
        let f0 = self.b46_g4_scaled(self.ram.rf32(st.s0 + 0x10), 0x0020_57c0);
        self.ram.wf32(st.s7 + 0x50, f0);
        self.b46_g4_t18a0a4(st, st.s0)
    }

    /// 0x184630 op 0xc2 (0x189fe0): the part's +0x50 = 0x1f4080 x 0x2057c8's constant, +0x54 = 0x1f4084 x
    /// 0x2057d0's.
    pub(crate) fn b46_op_c2(&mut self, st: &mut B46) -> bool {
        st.s0 = 0x001f_4070;
        let f0 = self.b46_g4_scaled(self.ram.rf32(st.s0 + 0x10), 0x0020_57c8);
        self.ram.wf32(st.s7 + 0x50, f0);
        let v = self.f_1ea918(self.ram.rf32(st.s0 + 0x14));
        let c = self.b46_g4_k(0x0020_57d0);
        let v = self.f_1e9550(v, c);
        self.b46_t18a030(st, v)
    }

    /// 0x184630 op 0xc3 (0x18a044): the part's +0x50 = 0x1f4080 x 0x2057d8's constant, +0x58 = 0x1f4084 x
    /// 0x2057e0's, then +0x58 again by 0x18a0a4 (0x1f4088 x 0x2057e8's).
    pub(crate) fn b46_op_c3(&mut self, st: &mut B46) -> bool {
        st.s0 = 0x001f_4070;
        let f0 = self.b46_g4_scaled(self.ram.rf32(st.s0 + 0x10), 0x0020_57d8);
        self.ram.wf32(st.s7 + 0x50, f0);
        let f0 = self.b46_g4_scaled(self.ram.rf32(st.s0 + 0x14), 0x0020_57e0);
        self.ram.wf32(st.s7 + 0x58, f0);
        self.b46_g4_t18a0a4(st, st.s0)
    }
    // ---- group G4: end

    // ---- group G5 (0x18b030): begin
    /// 0x18b030: the extra bone a3 of object a0 (a1 its matrices, a2 the frame's data, 0x90 bytes a bone) stepped as
    /// a chain link: its record (+0x18, 0x70 bytes) and part (+0x14, 0xb0 bytes). The bone's frame (0x1f4130, the
    /// parent's matrix through the frame data's +0x10) and its transpose (0x1f40b0); the pull 0x1f4080 = the
    /// matrix origin less the part's +0x80 (plus the record's momentum +0x40 on flag 1), scaled by +0x18; for a
    /// chain's links (record flags 0x300000) the bone index comes from the map (+0x34). Then: the gravity (flag 4,
    /// the vector table 0x210540 at +0x64), the up push (+0x14 unless state 0x40), the spread from two parts
    /// (0x2000), the twist taken from a part (state 0x10), the hits against the stage's groups (`b18_hits`), the
    /// floor (flag 8, `b18_floor`). The result moves either a chain link's position (`b18_link`) or the part's
    /// direction +0x70 (`b18_free`), whose angles are then limited (`b18_follow` on 0x10000, else `b18_limits`);
    /// flag 0x4000 turns the direction by the record's angles (`b18_tail`). Last the part's +0x80 = the bone's
    /// matrix origin (0x18a7d4).
    pub(crate) fn f_18b030(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let sp = frame_enter(&mut self.ram, 0xf0);
        self.ram.w32(sp + 0x20, a0);
        self.ram.w32(sp + 0x24, a1);
        self.ram.w32(sp + 0x28, a2);
        self.ram.w32(sp + 0x2c, a3);
        let map = self.ram.r32(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c) + 0x28);
        self.ram.w32(sp + 0x30, map);
        let recs = self.ram.r32(a0 + 0x18);
        self.ram.w32(sp + 0x34, recs);
        let s3 = recs.wrapping_add(a3.wrapping_mul(0x70));
        let parts = self.ram.r32(a0 + 0x14);
        self.ram.w32(sp + 0x38, parts);
        let s5 = parts.wrapping_add(a3.wrapping_mul(0xb0));
        if self.ram.r32(s3) & 0x30_0000 != 0 {
            let v = self.b18_map(sp, self.ram.ri16(s3 + 0x34) as i32 as u32);
            self.ram.w32(sp + 0x2c, v);
        }
        let fr = self.b18_frame(sp);
        let m = self.b18_mat(sp, self.ram.r32(fr + 8));
        self.f_1d7370(0x001f_4130, m, fr + 0x10, 0.0);
        self.ram.wv4(0x001f_4160, [0.0, 0.0, 0.0, 1.0]);
        self.f_1d7438(0x001f_40b0, 0x001f_4130, 0, 0.0);
        let mx = self.b18_mat(sp, self.ram.r32(sp + 0x2c));
        self.f_1d7570(0x001f_4080, mx + 0x30, s5 + 0x80);
        self.ram.w32(0x001f_408c, 0);
        let s0 = s3 + 0x40;
        if self.ram.r32(s3) & 1 != 0 {
            self.f_1d7558(0x001f_4080, 0x001f_4080, s0);
            self.f_1d7558(0x001f_4090, s0, 0x001f_4080);
            self.f_1d75a0(s0, 0x001f_4090, 0, gpf(&self.ram, 0x7cdc));
        }
        self.f_1d75a0(0x001f_4080, 0x001f_4080, 0, self.ram.rf32(s3 + 0x18));
        // s6: the pull inside the record's +0x20 (flag 0x200000); the floor step rewrites it (flag 8). The chain
        // link's step reads it only on flag 0x200000, where it is always set first.
        let mut s6 = 0u32;
        if self.ram.r32(s3) & 0x20_0000 != 0 {
            let x = Self::b18_dabs(self.ram.rf32(0x001f_4080));
            let z = Self::b18_dabs(self.ram.rf32(0x001f_4088));
            s6 = ((x + z) < self.ram.rf32(s3 + 0x20) as f64) as u32;
        }
        let v1 = self.ram.r32(s3);
        if v1 & 0x30_0000 == 0 && v1 & 4 != 0 {
            let g = 0x0021_0540u32.wrapping_add((self.ram.ri16(s3 + 0x64) as i32 as u32) << 4);
            self.f_1d7400(0x001f_40a0, g, 0, 0.0);
            self.f_1d7340(0x001f_4090, 0x001f_4130, s5 + 0x70);
            let (p, q) = (self.ram.rv4(0x001f_4090), self.ram.rv4(0x001f_40a0));
            let mut f21 = (p[0] * q[0] + p[1] * q[1]) + p[2] * q[2];
            f21 = (f21 - 1.0) * -0.5 + 1.0;
            let mut f20 = self.ram.rf32(s3 + 0x14) + self.ram.rf32(s3 + 0x1c);
            f20 *= 0.5;
            f20 *= self.ram.rf32(s3 + 0x20);
            let g = 0x0021_0540u32.wrapping_add((self.ram.ri16(s3 + 0x64) as i32 as u32) << 4);
            self.f_1d75a0(0x001f_4090, g, 0, f20 * f21);
            self.f_1d7558(0x001f_4080, 0x001f_4080, 0x001f_4090);
        }
        if self.ram.r32(s3 + 4) & 0x40 == 0 {
            let f = if self.ram.r32(s3) & 0x20 != 0 { self.ram.rf32(0x001f_4084) + self.ram.rf32(s3 + 0x14) } else { self.ram.rf32(0x001f_4084) - self.ram.rf32(s3 + 0x14) };
            self.ram.wf32(0x001f_4084, f);
        }
        if self.ram.r32(s3) & 0x2000 != 0 {
            let v1 = self.ram.r16(s3 + 0x36) as u32;
            let ma = self.b18_mat(sp, self.b18_map(sp, v1 & 0xff));
            let mb = self.b18_mat(sp, self.b18_map(sp, v1 >> 8));
            self.f_1d7558(0x001f_4090, ma + 0x30, mb + 0x30);
            self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.5);
            let mx = self.b18_mat(sp, self.ram.r32(sp + 0x2c));
            self.f_1d7570(0x001f_4090, mx + 0x30, 0x001f_4090);
            self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.75);
            self.f_1d7558(0x001f_4080, 0x001f_4080, 0x001f_4090);
        }
        if self.ram.r32(s3 + 4) & 0x10 != 0 {
            if self.ram.r32(s3) & 0x30_0000 == 0 {
                let i = self.ram.ri16(s3 + 0x34) as i32;
                if i >= 0 {
                    let ma = self.b18_mat(sp, self.b18_map(sp, i as u32));
                    let mx = self.b18_mat(sp, self.ram.r32(sp + 0x2c));
                    self.f_1d7570(0x001f_4090, ma + 0x30, mx + 0x30);
                    self.f_1d7400(0x001f_4090, 0x001f_4090, 0, 0.0);
                    self.f_1d7340(0x001f_4090, 0x001f_40b0, 0x001f_4090);
                    self.f_121ac4(0x001f_4090, 0x001f_4090);
                    self.ram.wf32(s3 + 0x2c, self.ram.rf32(0x001f_4094));
                } else {
                    let mut f20 = Self::b18_dabs(i as f32) as f32;
                    if 180.0 < f20 {
                        f20 -= 360.0;
                    }
                    self.ram.wf32(s3 + 0x2c, f20);
                }
            }
            self.ram.w32(s3 + 4, self.ram.r32(s3 + 4) & 0xffff_ffef);
        }
        self.b18_hits(sp, s3);
        if self.ram.r32(s3) & 8 != 0 {
            self.b18_floor(sp, s3, &mut s6);
        }
        self.f_1d7340(0x001f_4080, 0x001f_40b0, 0x001f_4080);
        self.f_1d7400(0x001f_4080, 0x001f_4080, 0, 0.0);
        if self.ram.r32(s3) & 0x30_0000 != 0 {
            self.b18_link(s3, s5, s6);
        } else {
            self.b18_free(sp, s3, s5);
            if self.ram.r32(s3) & 0x1_0000 != 0 {
                self.b18_follow(sp, s3, s5);
            } else {
                self.b18_limits(sp, s3, s5);
            }
        }
        self.b18_tail(s3, s5);
        let mx = self.b18_mat(sp, self.ram.r32(sp + 0x2c));
        self.f_18a7d4(s5, mx);
        frame_leave(&mut self.ram, sp, 0xf0);
    }

    /// The absolute value as 0x18b030 takes it (the float made a double, negated when below zero).
    fn b18_dabs(x: f32) -> f64 {
        let d = x as f64;
        if d < 0.0 {
            0.0 - d
        } else {
            d
        }
    }

    /// An angle (degrees) brought back once into [-180, 180] (below -180 plus 360, past 180 less 360).
    fn b18_wrap(f: f32) -> f32 {
        if f < -180.0 {
            f + 360.0
        } else if 180.0 < f {
            f - 360.0
        } else {
            f
        }
    }

    /// 0x18b030's bone data in the frame's data (+0x28 + the bone +0x2c x 0x90).
    fn b18_frame(&self, sp: u32) -> u32 {
        self.ram.r32(sp + 0x28).wrapping_add(self.ram.r32(sp + 0x2c).wrapping_mul(0x90))
    }

    /// The matrix `i` of 0x18b030's object (+0x24 + i x 0x40).
    fn b18_mat(&self, sp: u32, i: u32) -> u32 {
        self.ram.r32(sp + 0x24).wrapping_add(i << 6)
    }

    /// The model's map entry `i` (+0x30), sign-extended.
    fn b18_map(&self, sp: u32, i: u32) -> u32 {
        self.ram.ri16(self.ram.r32(sp + 0x30).wrapping_add(i << 1)) as i32 as u32
    }

    /// The part `i` (+0x38 + i x 0xb0).
    fn b18_part(&self, sp: u32, i: u32) -> u32 {
        self.ram.r32(sp + 0x38).wrapping_add(i.wrapping_mul(0xb0))
    }

    /// The program's inline normalize (VSQRT, VDIV): xyz scaled by 1 / length, w 0 (a zero length gives the
    /// largest float).
    fn b18_vnorm(&mut self, a: u32) {
        let v = self.ram.rv4(a);
        let l = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).abs().sqrt();
        let q = if l == 0.0 { f32::MAX } else { super::ps2_div(1.0, l) };
        self.ram.wv4(a, [v[0] * q, v[1] * q, v[2] * q, 0.0]);
    }

    /// 0x18b5bc..0x18b890: with stage groups (the object's +0xb0), state bit 31 and the frame's flags (0x20d5d4's
    /// +0x128) without 0x30000 or with 0x8000000, the shapes at +0x66 (up to five, to the first negative) tested
    /// against the groups (0x126fd8, class 0x4000): the first hit's push (0x12698c into 0x1f4070, reversed) turned
    /// into the bone's frame and made angles (0x121ac4; the bend at least 90 for states 0x180 unless
    /// 0x40000000, the twist kept from +0x2c unless 0x20000000), back to a direction (0x121b64) of the push's
    /// length in the parent's frame: the pull (state 0x100 set). Then the pull plus the rest vector 0x1f6fb0
    /// through the frame x +0x1c (half of it after a hit; without one, state 0x100 becomes 0x80).
    fn b18_hits(&mut self, sp: u32, s3: u32) {
        let mut tested = false;
        let a0 = self.ram.r32(sp + 0x20);
        if self.ram.r32(a0 + 0xb0) != 0 && (self.ram.r32(s3 + 4) as i32) < 0 {
            let v1 = self.ram.r32(self.ram.r32(0x0020_d5d4) + 0x128);
            if v1 & 0x3_0000 == 0 || v1 & 0x0800_0000 != 0 {
                tested = true;
            }
        }
        if tested {
            let mut s4 = 0u32;
            let mut s7 = 0u32;
            loop {
                let a1 = self.ram.ri16(s3 + (s4 << 1) + 0x66);
                if a1 < 0 {
                    break;
                }
                let g = self.ram.r32(self.ram.r32(sp + 0x20) + 0xb0);
                let v0 = self.f_126fd8(g, a1 as i32 as u32, 0x4000, 0, 0x001f_5138);
                if v0 == 0 {
                    s4 += 1;
                    if (s4 as i32) < 5 {
                        continue;
                    }
                    break;
                }
                self.f_12698c(0x001f_5138);
                let p = self.ram.rv4(0x001f_4070).map(|c| c * -1.0);
                self.ram.wv4(0x001f_4070, p);
                self.f_1d7340(0x001f_4090, 0x001f_40b0, 0x001f_4070);
                self.b18_vnorm(0x001f_4090);
                self.f_121ac4(0x001f_4090, 0x001f_4090);
                let v = self.ram.rv4(0x001f_4070);
                let f21 = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).abs().sqrt();
                let v1 = self.ram.r32(s3 + 4);
                if v1 & 0x4000_0000 == 0 && v1 & 0x180 != 0 && self.ram.rf32(0x001f_4090) < 90.0 {
                    self.ram.wf32(0x001f_4090, 90.0);
                }
                if self.ram.r32(s3 + 4) & 0x2000_0000 == 0 {
                    self.ram.wf32(0x001f_4094, self.ram.rf32(s3 + 0x2c));
                }
                self.f_121b64(0x001f_4070, 0x001f_4090);
                self.f_1d7340(0x001f_4070, 0x001f_4130, 0x001f_4070);
                let v = self.ram.rv4(0x001f_4070).map(|c| c * f21);
                self.ram.wv4(0x001f_4070, v);
                self.ram.w32(s3 + 4, self.ram.r32(s3 + 4) | 0x100);
                s7 += 1;
                self.ram.copy(0x001f_4080, 0x001f_4070, 16);
                break;
            }
            if s7 != 0 {
                self.f_17b094(0x001f_4090, 0x001f_4130, 0x001f_6fb0);
                let k = self.ram.rf32(s3 + 0x1c) * 0.5;
                self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, k);
                self.f_1d7558(0x001f_4080, 0x001f_4080, 0x001f_4090);
                return;
            }
            let v1 = self.ram.r32(s3 + 4);
            if v1 & 0x100 != 0 {
                self.ram.w32(s3 + 4, (v1 & 0xffff_feff) | 0x80);
            }
        }
        self.f_17b094(0x001f_4090, 0x001f_4130, 0x001f_6fb0);
        self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, self.ram.rf32(s3 + 0x1c));
        self.f_1d7558(0x001f_4080, 0x001f_4080, 0x001f_4090);
    }

    /// 0x18b8a0..0x18ba68 (flag 8): the floor. The bone's origin (the frame's +0x50 through the matrix: 0x1f40f0,
    /// 0x1f4120) and the matrix's own (+0x34) against the floor height gp - 0x6918 - 2.5: s6 bit 0 the matrix
    /// above it, bit 1 the origin; when either, the pull's y lifted to the floor and its x / z moved by the
    /// origin's offset, state 0x40 set and 0x20 cleared (unless flag 0x200); else state 0x40 becomes 0x20.
    fn b18_floor(&mut self, sp: u32, s3: u32, s6: &mut u32) {
        self.f_1d7660(0x001f_40f0, 0, 0, 0, 0.0);
        let fr = self.b18_frame(sp);
        self.f_1d7e80(0x001f_4120, fr + 0x50);
        let s4 = self.b18_mat(sp, self.ram.r32(sp + 0x2c));
        self.f_1d7370(0x001f_40f0, s4, 0x001f_40f0, 0.0);
        let floor = gpf(&self.ram, 0x6918) as f64 + -2.5;
        *s6 = ((self.ram.rf32(s4 + 0x34) as f64) > floor) as u32;
        let floor = gpf(&self.ram, 0x6918) as f64 + -2.5;
        if (self.ram.rf32(0x001f_4124) as f64) > floor {
            *s6 += 2;
        }
        if *s6 != 0 {
            let s1 = self.ram.rf32(0x001f_4084) as f64;
            let s0 = self.ram.rf32(0x001f_4124) as f64 + 2.5;
            let v = s0 - gpf(&self.ram, 0x6918) as f64;
            self.ram.wf32(0x001f_4084, (s1 + v) as f32);
            let f = (self.ram.rf32(s4 + 0x30) - self.ram.rf32(0x001f_4120)) + self.ram.rf32(0x001f_4080);
            self.ram.wf32(0x001f_4080, f);
            let f = (self.ram.rf32(s4 + 0x38) - self.ram.rf32(0x001f_4128)) + self.ram.rf32(0x001f_4088);
            self.ram.wf32(0x001f_4088, f);
            if self.ram.r32(s3) & 0x200 == 0 {
                let v = (self.ram.r32(s3 + 4) | 0x40) & 0xffff_ffdf;
                self.ram.w32(s3 + 4, v);
            }
        } else if self.ram.r32(s3) & 0x200 == 0 {
            let v1 = self.ram.r32(s3 + 4);
            if v1 & 0x40 != 0 {
                self.ram.w32(s3 + 4, (v1 & 0xffff_ffbf) | 0x20);
            }
        }
    }

    /// 0x18baa0..0x18bbf4 (a chain link, flags 0x300000): the part's +0x50 halved; the record's +0x50 moved by the
    /// pull less it x +0x24 through the momentum +0x40 (damped by gp - 0x7cd8); its angles (0x121ac4) bent at
    /// most to +0xa (half way, the momentum corrected); then, unless flag 0x200000 with the pull outside +0x20
    /// (s6 0), the part's +0x50 / +0x58 moved by the record's and clamped to [-1, 1] (0x17b0d8).
    fn b18_link(&mut self, s3: u32, s5: u32, s6: u32) {
        self.f_1d75a0(s5 + 0x50, s5 + 0x50, 0, 0.5);
        let s2 = s3 + 0x50;
        self.f_1d7570(0x001f_4080, 0x001f_4080, s2);
        self.f_1d75a0(0x001f_4080, 0x001f_4080, 0, self.ram.rf32(s3 + 0x24));
        let s1 = s3 + 0x40;
        self.f_1d7558(s1, s1, 0x001f_4080);
        self.f_1d75a0(s1, s1, 0, gpf(&self.ram, 0x7cd8));
        self.f_1d7558(s2, s2, s1);
        self.f_121ac4(0x001f_4090, s2);
        let f0 = self.ram.ri16(s3 + 0xa) as i32 as f32;
        let f2 = self.ram.rf32(0x001f_4090);
        if f0 < f2 {
            self.ram.wf32(0x001f_4090, (f0 - f2) * 0.5 + f2);
            self.ram.copy(0x001f_4080, s2, 16);
            self.f_121b64(s2, 0x001f_4090);
            self.f_1d7570(0x001f_4080, s2, 0x001f_4080);
            self.f_1d7558(s1, s1, 0x001f_4080);
        }
        if self.ram.r32(s3) & 0x20_0000 != 0 && s6 == 0 {
            return;
        }
        self.ram.wf32(s5 + 0x50, self.ram.rf32(s5 + 0x50) + self.ram.rf32(s3 + 0x50));
        self.ram.wf32(s5 + 0x58, self.ram.rf32(s5 + 0x58) + self.ram.rf32(s3 + 0x58));
        self.f_17b0d8(s5 + 0x50, s5 + 0x50, -1.0, 1.0);
    }

    /// 0x18bbf8..0x18c0a8 (a free bone): the direction +0x70 (reset from the record's angles +0x50 on flag
    /// 0x4000) moved by the pull's half-way point less it: with momentum (flag 2: x +0x24, clamped to 1/16 on
    /// 0x80, into +0x40 damped by gp - 0x7cd4), else an eighth (clamped on 0x80) under the state's spring: 0x20
    /// the moved bone's origin (through the part's scale +0x60 / offset +0x50 and the matrices) checked against
    /// the floor (under it: the direction kept and the bend eased to +0xa, or state 0x20 cleared); 0x40, or flag
    /// 0x10, a share of the pull given to the parent part (+0x70) when it is on and its bone active (for 0x40
    /// only without its states 0x60); 0x80 cleared without 0x100 and no move. Last the angles of the direction
    /// (0x1f4090, 0x121ac4).
    fn b18_free(&mut self, sp: u32, s3: u32, s5: u32) {
        if self.ram.r32(s3) & 0x4000 != 0 {
            self.f_121b64(s5 + 0x70, s3 + 0x50);
            self.ram.w32(s5 + 0x7c, 0);
        }
        let s0 = s5 + 0x70;
        self.f_1d7558(0x001f_4090, 0x001f_4080, s0);
        self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.5);
        self.f_1d7570(0x001f_4090, 0x001f_4090, s0);
        if self.ram.r32(s3) & 2 != 0 {
            self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, self.ram.rf32(s3 + 0x24));
            if self.ram.r32(s3) & 0x80 != 0 {
                self.b18_clamp16(0x001f_4090);
            }
            let s0 = s3 + 0x40;
            self.f_1d7558(s0, s0, 0x001f_4090);
            self.f_1d75a0(s0, s0, 0, gpf(&self.ram, 0x7cd4));
            self.f_1d7558(s5 + 0x70, s5 + 0x70, s0);
        } else {
            self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.125);
            if self.ram.r32(s3) & 0x80 != 0 {
                self.b18_clamp16(0x001f_4090);
            }
            let s6 = s5 + 0x70;
            if self.ram.r32(s3 + 4) & 0x20 != 0 {
                self.f_1d7558(0x001f_40a0, s6, 0x001f_4090);
                self.f_16ea48(0x001f_40b0, 0x001f_40a0);
                self.f_16e968(0x001f_40b0, 0x001f_40b0, s5 + 0x60);
                self.f_1d75b8(0x001f_40b0, 0x001f_40b0, s5 + 0x50);
                let fr = self.b18_frame(sp);
                self.f_1d7370(0x001f_40b0, fr + 0x10, 0x001f_40b0, 0.0);
                let m = self.b18_mat(sp, self.ram.r32(fr + 8));
                self.f_1d7370(0x001f_40b0, m, 0x001f_40b0, 0.0);
                self.f_1d7660(0x001f_40f0, 0, 0, 0, 0.0);
                self.f_1d7e80(0x001f_4120, fr + 0x50);
                self.f_1d7370(0x001f_40f0, 0x001f_40b0, 0x001f_40f0, 0.0);
                let floor = gpf(&self.ram, 0x6918) as f64 + -2.5;
                if (self.ram.rf32(0x001f_4124) as f64) < floor {
                    self.ram.copy(s6, 0x001f_40a0, 16);
                    self.f_121ac4(0x001f_40a0, 0x001f_40a0);
                    let f1 = self.ram.ri16(s3 + 0xa) as i32 as f32;
                    if self.ram.rf32(0x001f_40a0) <= f1 {
                        self.ram.w32(s3 + 4, self.ram.r32(s3 + 4) & 0xffff_ffdf);
                    } else {
                        let f0 = self.ram.ri16(s3 + 0xa) as i32 as f32;
                        let f2 = self.ram.rf32(0x001f_40a0);
                        self.ram.wf32(0x001f_40a0, (f0 - f2) * 0.125 + f2);
                        self.f_121b64(s5 + 0x70, 0x001f_40a0);
                    }
                }
            } else {
                let share = if self.ram.r32(s3 + 4) & 0x40 != 0 {
                    matches!(self.b18_parent(sp), Some(f) if f & 0x60 == 0)
                } else {
                    let v1 = self.ram.r32(s3 + 4);
                    if v1 & 0x80 != 0 {
                        if v1 & 0x100 == 0 {
                            self.ram.w32(s3 + 4, v1 & 0xffff_ff7f);
                        }
                        self.f_121ac4(0x001f_4090, s5 + 0x70);
                        return;
                    }
                    self.ram.r32(s3) & 0x10 != 0 && self.b18_parent(sp).is_some()
                };
                if share {
                    self.f_1d75a0(0x001f_4090, 0x001f_4090, 0, 0.5);
                    let s0 = s5 + 0x70;
                    self.f_1d7558(s0, s0, 0x001f_4090);
                    let fr = self.b18_frame(sp);
                    let p = self.b18_part(sp, self.ram.r32(fr + 8));
                    self.f_1d7570(0x001f_40a0, s0, p + 0x70);
                    self.f_1d75a0(0x001f_40a0, 0x001f_40a0, 0, 0.0625);
                    let p = self.b18_part(sp, self.ram.r32(fr + 8));
                    self.f_1d7558(p + 0x70, p + 0x70, 0x001f_40a0);
                } else {
                    self.f_1d7558(s5 + 0x70, s5 + 0x70, 0x001f_4090);
                }
            }
        }
        self.f_121ac4(0x001f_4090, s5 + 0x70);
    }

    /// 0x18bef0 / 0x18bf8c: the bone's parent part (the frame's +8) when it is on (+0 bit 8) and its bone record
    /// active (+4 bit 4): that record's flags.
    fn b18_parent(&self, sp: u32) -> Option<u32> {
        let fr = self.b18_frame(sp);
        let v1 = self.ram.r32(fr + 8);
        if self.ram.r32(self.b18_part(sp, v1)) & 8 == 0 {
            return None;
        }
        let r = self.ram.r32(sp + 0x34).wrapping_add(v1.wrapping_mul(0x70));
        let f = self.ram.r32(r + 4);
        if f & 4 == 0 {
            return None;
        }
        Some(f)
    }

    /// The vector at `a` clamped to [-1/16, 1/16] in all four lanes (VMAXx / VMINIx).
    fn b18_clamp16(&mut self, a: u32) {
        let v = self.ram.rv4(a).map(|c| c.max(-0.0625).min(0.0625));
        self.ram.wv4(a, v);
    }

    /// 0x18c0bc..0x18c364 (flag 0x10000): the angles follow the part of the map entry +0x36 (0x1f40a0): the bend
    /// at most +0xa; the twist set to +0x2c when the followed part's twist is near it (0x205850's constant) and
    /// the bend at least the followed part's; else the direction's own twist set to +0x2c when near it
    /// (0x205858's constant), or else turned around (+0x2c + 180) with the bend at most the followed part's; the
    /// direction made again (0x121b64).
    fn b18_follow(&mut self, sp: u32, s3: u32, s5: u32) {
        let p = self.b18_part(sp, self.b18_map(sp, self.ram.ri16(s3 + 0x36) as i32 as u32));
        self.f_121ac4(0x001f_40a0, p + 0x70);
        let f1 = self.ram.ri16(s3 + 0xa) as i32 as f32;
        if f1 < self.ram.rf32(0x001f_4090) {
            self.ram.wf32(0x001f_4090, f1);
        }
        let f20 = Self::b18_wrap(self.ram.rf32(0x001f_40a4) - self.ram.rf32(s3 + 0x2c));
        if Self::b18_dabs(f20) <= dconst(&self.ram, 0x0020_5850) {
            self.ram.wf32(0x001f_4094, self.ram.rf32(s3 + 0x2c));
            let (f0, f1) = (self.ram.rf32(0x001f_4090), self.ram.rf32(0x001f_40a0));
            if f0 < f1 {
                self.ram.wf32(0x001f_4090, f1);
            }
        } else {
            let f20 = Self::b18_wrap(self.ram.rf32(0x001f_4094) - self.ram.rf32(s3 + 0x2c));
            if Self::b18_dabs(f20) <= dconst(&self.ram, 0x0020_5858) {
                self.ram.wf32(0x001f_4094, self.ram.rf32(s3 + 0x2c));
            } else {
                let f20 = Self::b18_wrap(self.ram.rf32(s3 + 0x2c) + 180.0);
                self.ram.wf32(0x001f_4094, f20);
                let (f0, f1) = (self.ram.rf32(0x001f_4090), self.ram.rf32(0x001f_40a0));
                if f1 < f0 {
                    self.ram.wf32(0x001f_4090, f1);
                }
            }
        }
        self.f_121b64(s5 + 0x70, 0x001f_4090);
    }

    /// 0x18c54c.. / 0x18c6b0.. / 0x18c9b8..: the weight of an angle distance f (at most 90) by the half-word
    /// +0x12's modes: 1 - f / 90 (f first squared over 90 on mode 1) times the value at `at`, which modes 4 / 8 /
    /// 12 (bits 0xc) first scale in place by 1.25 / 1.5 / 2.
    fn b18_weight(&mut self, s3: u32, f: f32, at: u32) -> f32 {
        let mut f = f;
        let mut f0 = f / 90.0;
        if self.ram.r16(s3 + 0x12) & 3 == 1 {
            f *= f0;
            f0 = f / 90.0;
        }
        let v1 = self.ram.r16(s3 + 0x12) & 0xc;
        f = 1.0 - f0;
        match v1 {
            8 => {
                let x = self.ram.rf32(at) * 1.5;
                self.ram.wf32(at, x);
            }
            4 => {
                let x = self.ram.rf32(at) * 1.25;
                self.ram.wf32(at, x);
            }
            12 => {
                let x = self.ram.rf32(at);
                self.ram.wf32(at, x + x);
            }
            _ => {}
        }
        f * self.ram.rf32(at)
    }

    /// 0x18c36c..0x18cf14: the angles' limits. With flag 0x8000 and +0x12's modes 0x30: the bend eased half way
    /// to the weighted bend of one part (0x200: the mean of two parts' directions, else the map entry +0x36) or
    /// of two parts (0x400: the larger weight wins), the twist distances taken from +0x2c (or its opposite, mode
    /// 0x20); the bend kept in [0, 180]; the twist eased a quarter toward +0x2c (or its opposite) on modes 0x1800,
    /// else the twist range. Without a weight, the twist range (`b18_twist_range`). Then the stretch +0x54 eased
    /// (flags 0xc00000, by the pull's y and +8), the bend limit +0xa (unless states 0x60); on any change the
    /// direction made again (the momentum +0x40 corrected on flag 2).
    fn b18_limits(&mut self, sp: u32, s3: u32, s5: u32) {
        let mut s6 = 0i32;
        let mut f20: f32 = 0.0;
        let mut f21: f32 = 0.0;
        if self.ram.r32(s3) & 0x8000 != 0 && self.ram.r16(s3 + 0x12) & 0x30 != 0 {
            if self.ram.r16(s3 + 0x12) & 0x400 != 0 {
                let pa = self.b18_part(sp, self.b18_map(sp, self.ram.r8(s3 + 0x36) as u32));
                self.f_121ac4(sp, pa + 0x70);
                let pb = self.b18_part(sp, self.b18_map(sp, (self.ram.r16(s3 + 0x36) as u32) >> 8));
                self.f_121ac4(sp + 0x10, pb + 0x70);
                if self.ram.r16(s3 + 0x12) & 0x20 != 0 {
                    f20 = Self::b18_wrap(self.ram.rf32(s3 + 0x2c) + 180.0);
                    f21 = self.ram.rf32(sp + 0x14) - f20;
                    f20 = self.ram.rf32(sp + 4) - f20;
                } else {
                    let f1 = self.ram.rf32(s3 + 0x2c);
                    f20 = self.ram.rf32(sp + 4) - f1;
                    f21 = self.ram.rf32(sp + 0x14) - f1;
                }
                f20 = Self::b18_dabs(Self::b18_wrap(f20)) as f32;
                if f20 <= 90.0 {
                    f20 = self.b18_weight(s3, f20, sp);
                    s6 += 1;
                }
                f21 = Self::b18_dabs(Self::b18_wrap(f21)) as f32;
                if f21 <= 90.0 {
                    f21 = self.b18_weight(s3, f21, sp + 0x10);
                    s6 += 2;
                }
            } else {
                if self.ram.r16(s3 + 0x12) & 0x200 != 0 {
                    let v1 = self.ram.r16(s3 + 0x36) as u32;
                    let pa = self.b18_part(sp, self.b18_map(sp, v1 & 0xff));
                    let pb = self.b18_part(sp, self.b18_map(sp, v1 >> 8));
                    let (a, b) = (self.ram.rv4(pa + 0x70), self.ram.rv4(pb + 0x70));
                    let v = [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
                    self.ram.wv4(0x001f_40a0, v.map(|c| c * 0.5));
                    self.b18_vnorm(0x001f_40a0);
                    self.f_121ac4(0x001f_40a0, 0x001f_40a0);
                } else {
                    let p = self.b18_part(sp, self.b18_map(sp, self.ram.ri16(s3 + 0x36) as i32 as u32));
                    self.f_121ac4(0x001f_40a0, p + 0x70);
                }
                if self.ram.r16(s3 + 0x12) & 0x20 != 0 {
                    f20 = Self::b18_wrap(self.ram.rf32(s3 + 0x2c) + 180.0);
                    f20 = self.ram.rf32(0x001f_40a4) - f20;
                } else {
                    f20 = self.ram.rf32(0x001f_40a4) - self.ram.rf32(s3 + 0x2c);
                }
                f20 = Self::b18_dabs(Self::b18_wrap(f20)) as f32;
                if f20 <= 90.0 {
                    f20 = self.b18_weight(s3, f20, 0x001f_40a0);
                    s6 += 1;
                }
            }
        }
        let mut eased = false;
        if s6 != 0 {
            // 0x18ca8c: the first weight (1), the second (2), the larger of both (3).
            if s6 == 2 || (s6 == 3 && f20 < f21) {
                f20 = f21;
            }
            let f2 = self.ram.rf32(0x001f_4090);
            let f0 = (f20 - f2) * 0.5 + f2;
            self.ram.wf32(0x001f_4090, f0);
            if 180.0 < f0 {
                self.ram.wf32(0x001f_4090, 180.0);
            } else if self.ram.rf32(0x001f_4090) < 0.0 {
                self.ram.wf32(0x001f_4090, 0.0);
            }
            let v1 = self.ram.r16(s3 + 0x12) as u32;
            if v1 & 0x1800 != 0 {
                let f20 = if v1 & 0x800 != 0 { self.ram.rf32(s3 + 0x2c) } else { Self::b18_wrap(self.ram.rf32(s3 + 0x2c) + 180.0) };
                let f2 = self.ram.rf32(0x001f_4094);
                self.ram.wf32(0x001f_4094, (f20 - f2) * 0.25 + f2);
                eased = true;
            }
        }
        if !eased {
            self.b18_twist_range(s3, &mut s6);
        }
        let v1 = self.ram.r32(s3);
        if v1 & 0xc0_0000 != 0 {
            let f20 = if v1 & 0x40_0000 != 0 {
                (self.ram.rf32(0x001f_4084) - 1.0) * gpf(&self.ram, 0x7cd0)
            } else {
                let f1 = self.ram.rf32(0x001f_4084);
                if f1 < 0.0 {
                    f1 * gpf(&self.ram, 0x7ccc)
                } else {
                    0.0
                }
            };
            let (s0, f12) = if f20 == 0.0 {
                let s0 = self.ram.rf32(s5 + 0x54) as f64;
                (s0, -self.ram.rf32(s5 + 0x54))
            } else {
                let f20 = if 1.0 < f20 { 1.0 } else { f20 };
                let s0 = self.ram.rf32(s5 + 0x54) as f64;
                let f12 = (self.ram.ri16(s3 + 8) as i32 as f32) * -f20;
                (s0, f12 - self.ram.rf32(s5 + 0x54))
            };
            let v = (f12 * 0.125) as f64;
            self.ram.wf32(s5 + 0x54, (s0 + v) as f32);
        }
        if self.ram.r32(s3 + 4) & 0x60 == 0 {
            let f1 = self.ram.ri16(s3 + 0xa) as i32 as f32;
            if f1 < self.ram.rf32(0x001f_4090) {
                self.ram.wf32(0x001f_4090, f1);
                s6 += 1;
            }
        }
        if s6 == 0 {
            return;
        }
        if self.ram.r32(s3) & 2 != 0 {
            let s1 = s5 + 0x70;
            self.ram.copy(0x001f_40a0, s1, 16);
            self.f_121b64(s1, 0x001f_4090);
            self.f_1d7570(0x001f_40a0, s1, 0x001f_40a0);
            self.f_1d7558(s3 + 0x40, s3 + 0x40, 0x001f_40a0);
        } else {
            self.f_121b64(s5 + 0x70, 0x001f_4090);
        }
    }

    /// 0x18cbcc..0x18cd54: the twist range: the twist (0x1f4094) less +0x2c past +0xe or under +0xc set to a
    /// range end + +0x2c (the end first left by, remembered as states 0x400 / 0x200; inside the range both are
    /// cleared); when set, s6 += 10 and the twist (flag 0x40: mirrored, 180 - t or -180 - t below zero) stored.
    fn b18_twist_range(&mut self, s3: u32, s6: &mut i32) {
        let mut f20 = Self::b18_wrap(self.ram.rf32(0x001f_4094) - self.ram.rf32(s3 + 0x2c));
        let hi = self.ram.ri16(s3 + 0xe) as i32 as f32;
        if hi < f20 {
            if self.ram.r32(s3 + 4) & 0x200 == 0 {
                f20 = self.ram.ri16(s3 + 0xe) as i32 as f32 + self.ram.rf32(s3 + 0x2c);
                self.ram.w32(s3 + 4, self.ram.r32(s3 + 4) | 0x400);
            } else {
                f20 = self.ram.ri16(s3 + 0xc) as i32 as f32 + self.ram.rf32(s3 + 0x2c);
            }
            *s6 += 10;
        } else {
            let lo = self.ram.ri16(s3 + 0xc) as i32 as f32;
            let v0 = self.ram.r32(s3 + 4);
            if f20 < lo {
                if v0 & 0x400 == 0 {
                    f20 = self.ram.ri16(s3 + 0xc) as i32 as f32 + self.ram.rf32(s3 + 0x2c);
                    self.ram.w32(s3 + 4, self.ram.r32(s3 + 4) | 0x200);
                } else {
                    f20 = self.ram.ri16(s3 + 0xe) as i32 as f32 + self.ram.rf32(s3 + 0x2c);
                }
                *s6 += 10;
            } else {
                self.ram.w32(s3 + 4, v0 & 0xffff_f9ff);
            }
        }
        if *s6 < 10 {
            return;
        }
        if self.ram.r32(s3) & 0x40 != 0 {
            f20 = if f20 < 0.0 { -180.0 - f20 } else { 180.0 - f20 };
        }
        self.ram.wf32(0x001f_4094, f20);
    }

    /// 0x18cf18..0x18d0a4 (flag 0x4000): the direction's angles kept at the record's +0x50 / +0x54; with +0x5c
    /// zero the bend moved by +0x58 (past 180 folded back, below 0 negated, both turning the twist around) and the
    /// direction made again; else the direction turned in its own frame (0x16ea48, 0x17b094) by the angles (bend
    /// +0x58, twist +0x2c, or +0x5c + 360 when negative) and normalized.
    fn b18_tail(&mut self, s3: u32, s5: u32) {
        if self.ram.r32(s3) & 0x4000 == 0 {
            return;
        }
        self.f_121ac4(0x001f_4090, s5 + 0x70);
        self.ram.wf32(s3 + 0x50, self.ram.rf32(0x001f_4090));
        self.ram.wf32(s3 + 0x54, self.ram.rf32(0x001f_4094));
        let f1 = self.ram.rf32(s3 + 0x5c);
        let f2 = 0.0f32;
        if f1 == f2 {
            let f0 = self.ram.rf32(0x001f_4090) + self.ram.rf32(s3 + 0x58);
            self.ram.wf32(0x001f_4090, f0);
            if 180.0 < f0 {
                let f0 = f0 - 180.0;
                self.ram.wf32(0x001f_4090, 180.0 - f0);
                self.ram.wf32(0x001f_4094, self.ram.rf32(0x001f_4094) + 180.0);
            } else {
                let f1 = self.ram.rf32(0x001f_4090);
                if f1 < 0.0 {
                    self.ram.wf32(0x001f_4090, -f1);
                    self.ram.wf32(0x001f_4094, self.ram.rf32(0x001f_4094) + 180.0);
                }
            }
            self.f_121b64(s5 + 0x70, 0x001f_4090);
            return;
        }
        if f1 < f2 {
            let f20 = f1 + 360.0;
            self.ram.wf32(0x001f_4090, self.ram.rf32(s3 + 0x58));
            self.ram.wf32(0x001f_4094, f20);
            self.ram.wf32(0x001f_4098, f2);
            self.ram.wf32(0x001f_409c, f2);
        } else {
            self.ram.wf32(0x001f_4090, self.ram.rf32(s3 + 0x58));
            self.ram.wf32(0x001f_4094, self.ram.rf32(s3 + 0x2c));
            self.ram.w32(0x001f_4098, 0);
            self.ram.w32(0x001f_409c, 0);
        }
        self.ram.w32(0x001f_4098, 0);
        self.f_121b64(0x001f_4090, 0x001f_4090);
        let s1 = s5 + 0x70;
        self.f_16ea48(0x001f_4130, s1);
        self.f_17b094(0x001f_4090, 0x001f_4130, 0x001f_4090);
        self.f_17b0fc(s1, s1, 0x001f_4090);
        self.f_1d7400(s1, s1, 0, 0.0);
    }
    // ---- group G5: end

    // ---- group G7 (0x11dce4 and its callees): begin
    /// 0x11dce4: the display mode a0 set (when >= 0 it is kept at 0x1f430c; the scroll 0x1f4308 / 0x1f430a
    /// cleared): modes 0..7 (0x1fcb10's table) set the screen width (0x1f41b0: 320, 384, 512, 640 for mode / 2) and
    /// height (0x1f41b2: 224, or 448 for the odd modes, which also set the frame mode byte 0x1f420f, 0 for the even
    /// ones). Then the GS reset (0x1ce300: interlaced, NTSC, field mode unless frame mode, 0x1ce420), the double
    /// buffer block 0x1f4840 (0x1cf980: PSMCT32, the screen's size, Z test 3, Z format 0x31, cleared), the display's
    /// frame buffer pages (0x1f4258 / 0x1f425c / 0x1f4260 from the block's DISPFB / FRAME_1 / FRAME_2 by the buffer
    /// index 0x1f420c) and the free area after the Z buffer (0x1f4264), the projection block 0x1f4450 (aspect, Z
    /// scale, clip planes), the colour state reset (0x11e4c4), the display offsets (0x11dfec), the screen centre
    /// (0x11e31c) and the view screen matrix with the angle a1 (0x11e1b8).
    pub(crate) fn f_11dce4(&mut self, a0: u32, a1: u32) {
        let s2 = a1;
        self.ram.w16(0x001f_4308, 0);
        self.ram.w16(0x001f_430a, 0);
        if (a0 as i32) >= 0 {
            self.ram.w16(0x001f_430c, a0 as u16);
        }
        if a0 < 8 {
            let w: u16 = [0x140, 0x140, 0x180, 0x180, 0x200, 0x200, 0x280, 0x280][a0 as usize];
            let frame = a0 & 1;
            self.ram.w16(0x001f_41b0, w);
            self.ram.w16(0x001f_41b2, if frame != 0 { 0x1c0 } else { 0xe0 });
            self.ram.w8(0x001f_420f, frame as u8);
        }
        if self.ram.ri8(0x001f_420f) != 0 {
            self.f_1ce300(0, 1, 2, 0);
        } else {
            self.f_1ce300(0, 1, 2, 1);
        }
        self.f_1ce420();
        let w = self.ram.ri16(0x001f_41b0) as i32 as u32;
        let h = self.ram.ri16(0x001f_41b2) as i32 as u32;
        self.f_1cf980(0x001f_4840, 0, w, h, 3, 0x31, 1);
        let other = self.ram.r8(0x001f_420c) != 0;
        let v = if other { self.ram.r32(0x001f_4840 + 0x38) } else { self.ram.r32(0x001f_4850) };
        self.ram.w32(0x001f_4258, (v & 0x1ff) << 5);
        let v = if other { self.ram.r64(0x001f_4a10) } else { self.ram.r64(0x001f_48a0) } as u32;
        self.ram.w32(0x001f_425c, (v & 0x1ff) << 5);
        let v = if other { self.ram.r64(0x001f_4a20) } else { self.ram.r64(0x001f_48b0) } as u32;
        self.ram.w32(0x001f_4260, (v & 0x1ff) << 5);
        let w = self.ram.ri16(0x001f_41b0) as i32;
        let h = self.ram.ri16(0x001f_41b2) as i32;
        let pages = Self::g7_round_shift(w, 6).wrapping_mul(Self::g7_round_shift(h, 5)) << 5;
        self.ram.w32(0x001f_4264, (pages as u32).wrapping_add(self.ram.r32(0x001f_4260)));
        let p = 0x001f_4450;
        self.ram.wf32(p + 4, 1.0);
        self.ram.wf32(p + 8, (h as f32 * gpf(&self.ram, 0x7fe0)) / w as f32);
        self.ram.wf32(p + 0x14, 1.0);
        self.ram.wf32(p + 0x18, gpf(&self.ram, 0x7fdc));
        self.ram.wf32(p + 0x1c, 64.0);
        self.ram.wf32(p + 0x20, 65536.0);
        self.f_11e4c4(u32::MAX, u32::MAX, u32::MAX, u32::MAX, -1.0);
        self.f_11dfec(0, 0, 0, 0);
        self.f_11e31c(0);
        self.f_11e1b8(s2);
    }

    /// The program's rounded-up shift of a signed size: (x + 2^k - 1) >> k, or (x + 2 (2^k - 1)) >> k when that sum
    /// is negative (the compiler's signed division by 2^k of x + 2^k - 1).
    fn g7_round_shift(x: i32, k: u32) -> i32 {
        let m = (1i32 << k) - 1;
        let v = if x.wrapping_add(m) > -1 { x.wrapping_add(m) } else { x.wrapping_add(2 * m) };
        v >> k
    }

    /// 0x11dfec: the display's offsets moved: the scroll half-words 0x1f4308 / 0x1f430a by a0 / a1, the display
    /// position 0x1f4304 / 0x1f4306 by a2 / a3 (each kept in -0x40..0x40); both display environments of the
    /// double buffer block (0x1f4840, 0x1f4868) rebuilt at that position (0x1ce488), their frame buffer pages
    /// (DISPFB's low 9 bits) set to the scroll (x + y x the width in 64-pixel pages), the second one a screen
    /// further down unless in frame mode (0x1f420f).
    pub(crate) fn f_11dfec(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let b = 0x001f_4300;
        self.ram.w16(b + 8, self.ram.r16(b + 8).wrapping_add(a0 as u16));
        self.ram.w16(b + 0xa, self.ram.r16(b + 0xa).wrapping_add(a1 as u16));
        let x = self.ram.r16(b + 4).wrapping_add(a2 as u16);
        self.ram.w16(b + 4, x);
        let y = self.ram.r16(b + 6).wrapping_add(a3 as u16);
        self.ram.w16(b + 6, y);
        let x = x as i16;
        self.ram.w16(b + 4, x.clamp(-0x40, 0x40) as u16);
        let y = self.ram.ri16(b + 6);
        self.ram.w16(b + 6, y.clamp(-0x40, 0x40) as u16);
        let s1 = self.ram.ri16(b + 4) as i32 as u32;
        let s2 = self.ram.ri16(b + 6) as i32 as u32;
        for db in [0x001f_4840u32, 0x001f_4868] {
            let w = self.ram.ri16(0x001f_41b0) as i32 as u32;
            let h = self.ram.ri16(0x001f_41b2) as i32 as u32;
            self.f_1ce488(db, 0, w, h, s1, s2);
        }
        let s3 = 0x001f_4840;
        let sx = self.ram.ri16(b + 8) as i32;
        let sy = self.ram.ri16(b + 0xa) as i32;
        let t1 = Self::g7_round_shift(self.ram.ri16(0x001f_41b0) as i32, 6);
        let a2 = (sx.wrapping_add(sy.wrapping_mul(t1)) & 0x1ff) as u64;
        let v = (self.ram.r64(s3 + 0x10) & !0x1ff) | a2;
        self.ram.w64(s3 + 0x10, v);
        let a3 = (self.ram.r64(s3 + 0x38) & !0x1ff) | a2;
        self.ram.w64(s3 + 0x38, a3);
        if self.ram.ri8(0x001f_420f) == 0 {
            let a0 = self.ram.r32(s3 + 0x38) & 0x1ff;
            let v = Self::g7_round_shift(self.ram.ri16(0x001f_41b2) as i32, 5);
            let a0 = (a0.wrapping_add(t1.wrapping_mul(v) as u32) & 0x1ff) as u64;
            self.ram.w64(s3 + 0x38, (a3 & !0x1ff) | a0);
        }
    }

    /// 0x11e31c: the screen's centre (0x1f41b4 / 0x1f41b6) by the layout a0 (a0 / 16: 0 the middle (0x800,
    /// 0x800), 1 left or right of it (x 0x400 or 0xc00 by a0 & 0xf, y 0x800), 2 above or below (x 0x800, y 0x400 or
    /// 0xc00); others keep it), copied as floats to the projection block (0x1f445c / 0x1f4460); the screen's top
    /// left (0x1f41b8 / 0x1f41ba) from it, the height halved in frame mode.
    pub(crate) fn f_11e31c(&mut self, a0: u32) {
        let a = a0 as i32;
        let n = (if a > -1 { a } else { a.wrapping_add(0xf) }) >> 4;
        let set = match n {
            0 => Some((0x800u16, 0x800u16)),
            1 => Some(if a0 & 0xf == 0 { (0x400, 0x800) } else { (0xc00, 0x800) }),
            2 => Some(if a0 & 0xf == 0 { (0x800, 0x400) } else { (0x800, 0xc00) }),
            _ => None,
        };
        if let Some((x, y)) = set {
            self.ram.w16(0x001f_41b4, x);
            self.ram.w16(0x001f_41b6, y);
        }
        let p = 0x001f_4450;
        let cx = self.ram.r16(0x001f_41b4);
        self.ram.wf32(p + 0xc, self.ram.ri16(0x001f_41b4) as f32);
        let cy = self.ram.r16(0x001f_41b6);
        self.ram.wf32(p + 0x10, self.ram.ri16(0x001f_41b6) as f32);
        let w = self.ram.ri16(0x001f_41b0) as i32;
        let half = (w + ((w as u32) >> 31) as i32) >> 1;
        self.ram.w16(0x001f_41b8, cx.wrapping_sub(half as u16));
        if self.ram.ri8(0x001f_420f) == 0 {
            self.ram.w16(0x001f_41ba, cy.wrapping_sub(self.ram.r16(0x001f_41b2)));
        } else {
            let h = self.ram.ri16(0x001f_41b2) as i32;
            let half = (h + ((h as u32) >> 31) as i32) >> 1;
            self.ram.w16(0x001f_41ba, self.ram.r16(0x001f_41b6).wrapping_sub(half as u16));
        }
    }

    /// 0x11e1b8: the view's angle a0 (kept at 0x1f41bc when >= 0) made the screen distance (0x1f4450: the width
    /// over the tangent of half the angle, by the sine table), then the view screen matrix 0x1f4480 from the
    /// projection block 0x1f4450 (0x1d7b48).
    pub(crate) fn f_11e1b8(&mut self, a0: u32) {
        if (a0 as i32) >= 0 {
            self.ram.w32(0x001f_41bc, a0);
        }
        let a1 = 0x001f_4450;
        let w = self.ram.ri16(0x001f_41b0) as f32;
        let v = self.ram.ri32(0x001f_41bc);
        let v = (v.wrapping_add(((v as u32) >> 31) as i32) >> 1).wrapping_add(2);
        let t = self.ram.r32(SINE_TABLE);
        let s = self.ram.rf32(((v as u32) & 0xfffc).wrapping_add(t));
        let c = self.ram.rf32(((((v >> 2).wrapping_add(0x1000)) as u32 & 0x3fff) << 2).wrapping_add(t));
        let f12 = w / (s / c);
        self.ram.wf32(a1, f12);
        let farz = self.ram.rf32(a1 + 0x20);
        let f: [f32; 7] = std::array::from_fn(|i| self.ram.rf32(a1 + 4 + 4 * i as u32));
        self.f_1d7b48(a1 + 0x30, f12, f[0], f[1], f[2], f[3], f[4], f[5], f[6], farz);
    }

    /// 0x1d7b48: sceVu0ViewScreenMatrix: a0 = the screen scale (f12 on x and y, w from z) times the matrix of the
    /// aspect (f13, f14), the centre (f15, f16) and the Z mapping of the range nearz f19 .. farz (the caller's
    /// stack word) onto zmax f18 .. zmin f17 (0x1d7370 of the two).
    pub(crate) fn f_1d7b48(&mut self, a0: u32, f12: f32, f13: f32, f14: f32, f15: f32, f16: f32, f17: f32, f18: f32, f19: f32, farz: f32) {
        let f0 = -f17 + f18;
        let mut f20 = -f18 * f19;
        let mut f21 = farz * f19;
        let f17b = f17 * farz;
        let f19b = -f19 + farz;
        f21 *= f0;
        f20 += f17b;
        f21 /= f19b;
        f20 /= f19b;
        let sp = frame_enter(&mut self.ram, 0xa0);
        self.f_1d7660(a0, 0, 0, 0, 0.0);
        self.ram.wf32(a0 + 0x14, f12);
        self.ram.wf32(a0, f12);
        self.ram.w32(a0 + 0x28, 0);
        self.ram.w32(a0 + 0x3c, 0);
        self.ram.wf32(a0 + 0x2c, 1.0);
        self.ram.wf32(a0 + 0x38, 1.0);
        self.f_1d7660(sp, 0, 0, 0, 0.0);
        self.ram.wf32(sp, f13);
        self.ram.wf32(sp + 0x14, f14);
        self.ram.wf32(sp + 0x28, f21);
        self.ram.wf32(sp + 0x30, f15);
        self.ram.wf32(sp + 0x34, f16);
        self.ram.wf32(sp + 0x38, f20);
        self.f_1d7370(a0, sp, a0, 0.0);
        frame_leave(&mut self.ram, sp, 0xa0);
    }

    /// 0x1ce410: libgraph's state block (0x1f9200: +0 interlace, +2 the video mode, +4 the field mode, +6 the GS
    /// revision, +8 / +0xc the interrupt handler's flag and id).
    pub(crate) fn f_1ce410(&mut self) -> u32 {
        0x001f_9200
    }

    /// 0x1ce300: sceGsResetGraph(a0 mode, a1 interlace, a2 video mode, a3 field mode). Mode 0 keeps the settings in
    /// libgraph's block (interlace, video mode, field mode != 0) and forgets its interrupt handler (+8 / +0xc
    /// cleared when set). Left out (hardware): the GS CSR reset writes (mode 1's only effect), the GS revision the
    /// program reads back from CSR into +6, the IMR / interrupt handler / SetGsCrt kernel calls.
    pub(crate) fn f_1ce300(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if a0 as i16 != 0 {
            return;
        }
        let g = self.f_1ce410();
        self.ram.w16(g, a1 as i16 as u16);
        self.ram.w16(g + 2, a2 as i16 as u16);
        self.ram.w16(g + 4, (a3 as i16 != 0) as u16);
        if self.ram.r32(g + 8) != 0 {
            self.ram.w32(g + 0xc, 0);
            self.ram.w32(g + 8, 0);
        }
    }

    /// 0x1ce420: sceGsResetPath: the VIF1 / VU1 / GIF reset and the GIF's PATH3 mask, all hardware registers and
    /// nothing in RAM: no effect for the engine.
    pub(crate) fn f_1ce420(&mut self) {}

    /// 0x1ce488: sceGsSetDefDispEnv(a0 the display environment, a1 psm, a2 width, a3 height, a4 x, a5 y): PMODE
    /// 0x66, SMODE2 (2 progressive, 3 interlaced field, 1 interlaced frame, by libgraph's block), DISPFB (the
    /// width in 64-pixel pages, psm), DISPLAY (the magnification 2560 / width, the position by the video mode:
    /// NTSC 0x27c with 0x32 interlaced or 0x19, PAL 0x290 with 0x48 or 0x24; the height doubled for an interlaced
    /// field display; a video mode neither NTSC nor PAL leaves it, with a message), BGCOLOR 0.
    pub(crate) fn f_1ce488(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) {
        let psm = a1 as i16 as i64;
        let w = a2 as i16 as i32;
        let h = a3 as i16 as i32;
        let dx = a4 as i16 as i32;
        let dy = a5 as i16 as i32;
        let g = self.f_1ce410();
        self.ram.w64(a0, 0x66);
        let inter = self.ram.ri16(g);
        let smode2 = if inter == 0 {
            2
        } else if self.ram.ri16(g + 4) != 0 {
            3
        } else {
            1
        };
        self.ram.w64(a0 + 8, smode2);
        let fbw = ((((w + 0x3f) >> 6) & 0x3f) as i64) << 9;
        self.ram.w64(a0 + 0x10, (((psm & 0xf) << 15) | fbw) as u64);
        let offs = match self.ram.ri16(g + 2) {
            2 => Some(if inter == 1 { (0x27c, 0x32) } else { (0x27c, 0x19) }),
            3 => Some(if inter == 1 { (0x290, 0x48) } else { (0x290, 0x24) }),
            _ => None,
        };
        if let Some((ox, oy)) = offs {
            let magh = if w == 0 { 0 } else { (w + 0x9ff).wrapping_div(w) };
            let dyv = (((dy + oy) & 0xfff) as i64) << 12;
            let dxv = (dx.wrapping_mul(magh) as i64 + ox) & 0xfff;
            let maghv = ((magh - 1) as i64) << 23;
            let dwv = ((magh.wrapping_mul(w) - 1) as i64) << 32;
            let dh = if inter == 1 && self.ram.ri16(g + 4) != 0 { (h << 1) - 1 } else { h - 1 };
            let dhv = (dh as i64) << 44;
            self.ram.w64(a0 + 0x18, (maghv | dwv | dxv | dhv | dyv) as u64);
        } else {
            self.f_1ebbd8(0x0020_9d88);
        }
        self.ram.w64(a0 + 0x20, 0);
    }

    /// 0x1cfcc8: the frame buffer's size in 2048-word pages for psm a0 and the size a1 x a2 (64 x 32 pixel pages,
    /// 64 x 64 for the 16-bit formats), doubled unless libgraph's block is interlaced with field mode off. Signed
    /// 16 bits.
    pub(crate) fn f_1cfcc8(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let psm = a0 as i16 as i32;
        let w = a1 as i16 as i32;
        let h = a2 as i16 as i32;
        let g = self.f_1ce410();
        let s0 = Self::g7_round_shift(w, 6);
        let a2 = if psm & 2 != 0 { Self::g7_round_shift(h, 6) } else { Self::g7_round_shift(h, 5) };
        let n = s0.wrapping_mul(a2);
        let single = self.ram.r64(g) & 0xffff_0000_ffff == 1;
        let v = if single { n << 16 } else { n << 17 };
        (v >> 16) as u32
    }

    /// 0x1cfd90: sceGsSetDefDrawEnv for context 1: the A+D list a0 (FRAME_1, ZBUF_1, XYOFFSET_1, SCISSOR_1,
    /// PRMODECONT, COLCLAMP, DTHE, TEST_1) for psm a1, the size a2 x a3, the Z test a4 (0: Z writes masked, TEST
    /// always), the Z format a5; gives 8 (the list's entries). Only the list in RAM: the GS gets it later.
    pub(crate) fn f_1cfd90(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        self.g7_draw_env(a0, a1, a2, a3, a4, a5, false)
    }

    /// 0x1d0168: as 0x1cfd90 for context 2 (FRAME_2, ZBUF_2, XYOFFSET_2, SCISSOR_2, TEST_2; its FRAME's width in
    /// pages is width / 64 not rounded up).
    pub(crate) fn f_1d0168(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        self.g7_draw_env(a0, a1, a2, a3, a4, a5, true)
    }

    /// 0x1cfd90 / 0x1d0168's body (`ctx2`: the second context's registers and FRAME width).
    fn g7_draw_env(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, ctx2: bool) -> u32 {
        let psm = a1 as i16 as i32;
        let w = a2 as i16 as i32;
        let h = a3 as i16 as i32;
        let ztest = a4 as i16 as i32;
        let zpsm = a5 as i16 as i32;
        let fbw = if ctx2 { w >> 6 } else { (w + 0x3f) >> 6 };
        let frame = ((((fbw & 0x3f) as i64) << 16) | (((psm & 0xf) as i64) << 24)) as u64;
        self.ram.w64(a0 + 8, if ctx2 { 0x4d } else { 0x4c });
        self.ram.w64(a0, frame);
        self.ram.w64(a0 + 0x18, if ctx2 { 0x4f } else { 0x4e });
        let zbp = self.f_1cfcc8(psm as u32, w as u32, h as u32) as i16 as i64;
        let mut zbuf = zbp | (((zpsm & 0xf) as i64) << 24);
        if ztest == 0 {
            zbuf |= 1 << 32;
        }
        self.ram.w64(a0 + 0x10, zbuf as u64);
        let oy = 0x800 - ((h >> 1) as i16 as i64);
        let ox = 0x800 - ((w >> 1) as i16 as i64);
        let xyoffset = (ox << 4) | (oy << 36);
        let scissor = (((w - 1) as i64) << 16) | (((h - 1) as i64) << 48);
        let prmodecont = self.ram.r64(a0 + 0x40) | 1;
        let colclamp = self.ram.r64(a0 + 0x50) | 1;
        self.ram.w64(a0 + 0x28, if ctx2 { 0x19 } else { 0x18 });
        self.ram.w64(a0 + 0x20, xyoffset as u64);
        self.ram.w64(a0 + 0x38, if ctx2 { 0x41 } else { 0x40 });
        self.ram.w64(a0 + 0x30, scissor as u64);
        self.ram.w64(a0 + 0x48, 0x1a);
        self.ram.w64(a0 + 0x40, prmodecont);
        self.ram.w64(a0 + 0x58, 0x46);
        self.ram.w64(a0 + 0x50, colclamp);
        self.ram.w64(a0 + 0x68, 0x45);
        let dthe = if psm & 2 != 0 { self.ram.r64(a0 + 0x60) | 1 } else { self.ram.r64(a0 + 0x60) & !1 };
        self.ram.w64(a0 + 0x60, dthe);
        self.ram.w64(a0 + 0x78, if ctx2 { 0x48 } else { 0x47 });
        let test = if ztest != 0 { (((ztest & 3) as u64) << 17) | 0x10000 } else { 0x30000 };
        self.ram.w64(a0 + 0x70, test);
        8
    }

    /// 0x1cff78: sceGsSetDefClear: the A+D list a0 that clears the rectangle (a2, a3) .. (+a4, +a5) (12.4 fixed
    /// point) to the colour a6 r, a7 g, `b`, `a` and the depth `z` (the caller's stack words): TEST_1 always
    /// passing, a sprite (PRIM 6), RGBAQ (Q 1.0), the two XYZ2 corners, TEST_1 back to the Z test a1 (0: always).
    /// Gives 6.
    pub(crate) fn f_1cff78(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32, b: u32, a: u32, z: u32) -> u32 {
        let x = a2 as i16 as i32;
        let y = a3 as i16 as i32;
        let w = a4 as i16 as i32;
        let h = a5 as i16 as i32;
        let z = (z as u64) << 32;
        let rgbaq = (a6 as u64 & 0xff) | (0xfe00u64 << 46) | ((b as u64 & 0xff) << 16) | ((a7 as u64 & 0xff) << 8) | ((a as u64 & 0xff) << 24);
        let xyz0 = (((x << 4) as i64) | (((y << 4) as i64) << 16)) as u64 | z;
        let xyz1 = ((((x + w) << 4) as i64) | ((((y + h) << 4) as i64) << 16)) as u64 | z;
        let ztest = a1 as i16 as i32;
        self.ram.w64(a0 + 0x10, 6);
        self.ram.w64(a0 + 0x28, 1);
        self.ram.w64(a0 + 0x20, rgbaq);
        self.ram.w64(a0 + 0x30, xyz0);
        self.ram.w64(a0 + 0x48, 5);
        self.ram.w64(a0 + 0x40, xyz1);
        self.ram.w64(a0 + 0x58, 0x47);
        self.ram.w64(a0 + 8, 0x47);
        self.ram.w64(a0, 0x30000);
        self.ram.w64(a0 + 0x18, 0);
        self.ram.w64(a0 + 0x38, 5);
        let test = if ztest != 0 { (((ztest & 3) as u64) << 17) | 0x10000 } else { 0x30000 };
        self.ram.w64(a0 + 0x50, test);
        6
    }

    /// 0x1cf980: sceGsSetDefDBuff(a0 the double buffer block, a1 psm, a2 width, a3 height, a4 Z test, a5 Z format,
    /// a6 clear): the two display environments (+0, +0x28, 0x1ce488 at 0, 0), the two buffers' draw environments
    /// (+0x60 / +0xe0 buffer 0, +0x1d0 / +0x250 buffer 1, contexts 1 and 2), when clearing their clear lists
    /// (+0x160, +0x2d0, 0x1cff78 over the screen at the drawing offset); the GIF tags of the two packets (+0x50,
    /// +0x1c0: 16 A+D entries, 22 when clearing, EOP); unless the display is interlaced with field mode off,
    /// buffer 0's display (+0x38) and buffer 1's draw frames (+0x60, +0xe0) at the page after the first frame (half
    /// 0x1cfcc8's size).
    pub(crate) fn f_1cf980(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32) {
        let s2 = a0;
        let psm = a1 as i16 as i32 as u32;
        let w = a2 as i16 as i32;
        let h = a3 as i16 as i32;
        let ztest = a4 as i16 as i32 as u32;
        let zpsm = a5 as i16 as i32 as u32;
        let clear = a6 as i16;
        let g = self.f_1ce410();
        self.f_1ce488(s2, psm, w as u32, h as u32, 0, 0);
        self.f_1ce488(s2 + 0x28, psm, w as u32, h as u32, 0, 0);
        self.f_1cfd90(s2 + 0x60, psm, w as u32, h as u32, ztest, zpsm);
        self.f_1d0168(s2 + 0xe0, psm, w as u32, h as u32, ztest, zpsm);
        self.f_1cfd90(s2 + 0x1d0, psm, w as u32, h as u32, ztest, zpsm);
        self.f_1d0168(s2 + 0x250, psm, w as u32, h as u32, ztest, zpsm);
        if clear != 0 {
            let x = 0x800 - (w >> 1);
            let y = 0x800 - (h >> 1);
            for at in [0x160u32, 0x2d0] {
                self.f_1cff78(s2 + at, ztest, x as u32, y as u32, w as u32, h as u32, 0, 0, 0, 0, 0);
            }
        }
        self.ram.fill(s2 + 0x50, 0, 16);
        self.ram.fill(s2 + 0x1c0, 0, 16);
        let n = if clear != 0 { 0x16u64 } else { 0x10 };
        let tag = |old: u64| (((old & !0x7fff) | n | 0x8000) & (u64::MAX >> 4)) | (1u64 << 60);
        let t0 = tag(self.ram.r64(s2 + 0x50));
        let t1 = tag(self.ram.r64(s2 + 0x1c0));
        let r0 = (self.ram.r64(s2 + 0x58) & !0xf) | 0xe;
        let r1 = (self.ram.r64(s2 + 0x1c8) & !0xf) | 0xe;
        self.ram.w64(s2 + 0x50, t0);
        self.ram.w64(s2 + 0x58, r0);
        self.ram.w64(s2 + 0x1c0, t1);
        self.ram.w64(s2 + 0x1c8, r1);
        let v = self.f_1cfcc8(psm, w as u32, h as u32);
        let flags = self.ram.r64(g) & 0xffff_0000_ffff;
        if flags != 0x1_0000_0001 && self.ram.ri16(g) != 0 {
            return;
        }
        let a1 = (v as i32) >> 1;
        let v1 = (a1 as i16 as i64 & 0x1ff) as u64;
        let a1 = (a1 & 0x1ff) as u64;
        let e0 = (self.ram.r64(s2 + 0xe0) & !0x1ff) | a1;
        let d1 = (self.ram.r64(s2 + 0x38) & !0x1ff) | v1;
        let f0 = (self.ram.r64(s2 + 0x60) & !0x1ff) | a1;
        self.ram.w64(s2 + 0xe0, e0);
        self.ram.w64(s2 + 0x38, d1);
        self.ram.w64(s2 + 0x60, f0);
    }
    // ---- group G7: end

    // ---- group G6 (0x10cda0 and its callees): begin
    /// 0x10cda0: a boned model part's packet kept up to date for the frame: the part a1's display list (+4, +2
    /// commands) is walked beside its GS packet (a0, the part's +0xc, a cursor in the stack word sp + 0, sp + 4 its
    /// copy), each command's packet block skipped by its size; the triangle commands (0x18 / 0x1a: 0x10c558 /
    /// 0x10c1b0, 0x25: 0x10c9c4) set each triangle's facing sign in the packet from the bone matrices a2 (0x40
    /// bytes each). The other commands only move the cursors (0x1b 0x10c900, 0x1c 0x10c960, 0x1f 0x10c92c, 0x20
    /// 0x10c994, 0x26 0x10cd70, 0x28 0x10ac28); an unknown command (0x10cda0's table at 0x1fb670) leaves both.
    /// The facing signs are the packet's (the VU1 program's input); the engine draws from the model itself and
    /// builds no packet (the part's +0xc stays 0), so nothing of the engine reads them. With no packet (a0 0) the
    /// function does nothing: the program always has one, and its writes would land in the RAM's first pages.
    pub(crate) fn f_10cda0(&mut self, a0: u32, a1: u32, a2: u32) {
        if a0 == 0 {
            return;
        }
        let sp = frame_enter(&mut self.ram, 0x60);
        let s3 = a1;
        let s1 = a2;
        let mut s0 = self.ram.r32(s3 + 4);
        self.ram.w32(sp, a0);
        self.ram.w32(sp + 4, a0);
        self.f_10ac48(sp);
        self.ram.w32(sp + 4, self.ram.r32(sp));
        let mut s2 = 0i32;
        while s2 < self.ram.r16(s3 + 2) as i32 {
            match self.ram.r8(s0) {
                0x18 => s0 = self.f_10c558(sp, s0, s1),
                0x1a => s0 = self.f_10c1b0(sp, s0, s1),
                0x1b => s0 = self.f_10c900(sp, s0),
                0x1c => s0 = self.f_10c960(sp, s0),
                0x1f => s0 = self.f_10c92c(sp, s0),
                0x20 => s0 = self.f_10c994(sp, s0),
                0x25 => s0 = self.f_10c9c4(sp, s0, s1),
                0x26 => s0 = self.f_10cd70(sp, s0),
                0x28 => s0 = self.f_10ac28(sp, s0 + 0x10, s0),
                _ => {}
            }
            self.ram.w32(sp + 4, self.ram.r32(sp));
            s2 += 1;
        }
        self.ram.w32(sp, self.ram.r32(sp).wrapping_add(0x10));
        frame_leave(&mut self.ram, sp, 0x60);
    }

    /// 0x10ac48: the packet cursor *a0 past its header (0x30 bytes).
    pub(crate) fn f_10ac48(&mut self, a0: u32) {
        self.ram.w32(a0, self.ram.r32(a0).wrapping_add(0x30));
    }

    /// 0x10ac28: command 0x28 (GS register settings, a2 the command, a1 its records): the packet cursor *a0 past
    /// its block (0x30 + 16 a record), the records' end returned.
    pub(crate) fn f_10ac28(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let n = (self.ram.r8(a2 + 1) as u32) << 4;
        self.ram.w32(a0, self.ram.r32(a0).wrapping_add(n + 0x30));
        a1.wrapping_add(n)
    }

    /// 0x10c900: command 0x1b (16-byte records): the packet cursor *a0 past its block (0x40 + 0x40 a record), the
    /// command's end (a1 + 0x10 + 16 a record) returned.
    pub(crate) fn f_10c900(&mut self, a0: u32, a1: u32) -> u32 {
        let n = self.ram.r8(a1 + 1) as u32;
        let v1 = self.ram.r32(a0).wrapping_add(0x30).wrapping_add(n << 6).wrapping_add(0x10);
        self.ram.w32(a0, v1);
        (a1 + 0x10).wrapping_add(n << 4)
    }

    /// 0x10c92c: command 0x1f (0x30-byte records): the packet cursor *a0 past its block (0x60 + 0xa0 a record), the
    /// command's end returned.
    pub(crate) fn f_10c92c(&mut self, a0: u32, a1: u32) -> u32 {
        self.skip_a0(a0, a1)
    }

    /// 0x10c960: command 0x1c, as 0x10c92c.
    pub(crate) fn f_10c960(&mut self, a0: u32, a1: u32) -> u32 {
        self.skip_a0(a0, a1)
    }

    /// 0x10c92c / 0x10c960: 0x30-byte records, 0xa0 bytes of packet each after 0x60.
    fn skip_a0(&mut self, a0: u32, a1: u32) -> u32 {
        let n = self.ram.r8(a1 + 1) as u32;
        let v1 = self.ram.r32(a0).wrapping_add(0x50).wrapping_add(n.wrapping_mul(0xa0)).wrapping_add(0x10);
        self.ram.w32(a0, v1);
        (a1 + 0x10).wrapping_add(n.wrapping_mul(0x30))
    }

    /// 0x10c994: command 0x20 (0x18-byte records): the packet cursor *a0 past its block (0x40 + 0x40 a record), the
    /// command's end returned.
    pub(crate) fn f_10c994(&mut self, a0: u32, a1: u32) -> u32 {
        self.skip_18(a0, a1)
    }

    /// 0x10cd70: command 0x26, as 0x10c994.
    pub(crate) fn f_10cd70(&mut self, a0: u32, a1: u32) -> u32 {
        self.skip_18(a0, a1)
    }

    /// 0x10c994 / 0x10cd70: 0x18-byte records, 0x40 bytes of packet each after 0x40.
    fn skip_18(&mut self, a0: u32, a1: u32) -> u32 {
        let n = self.ram.r8(a1 + 1) as u32;
        let v1 = self.ram.r32(a0).wrapping_add(0x30).wrapping_add(n << 6).wrapping_add(0x10);
        self.ram.w32(a0, v1);
        (a1 + 0x10).wrapping_add(n.wrapping_mul(0x18))
    }

    /// 0x10c558: command 0x18 (triangles with bones, 0x18-byte records): see `facing_signs`.
    pub(crate) fn f_10c558(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.facing_signs(a0, a1, a2, 0x18)
    }

    /// 0x10c1b0: command 0x1a, the same code as 0x10c558.
    pub(crate) fn f_10c1b0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.facing_signs(a0, a1, a2, 0x18)
    }

    /// 0x10c9c4: command 0x25 (0x30-byte records), the same code as 0x10c558.
    pub(crate) fn f_10c9c4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.facing_signs(a0, a1, a2, 0x30)
    }

    /// 0x10c558 / 0x10c1b0 / 0x10c9c4: a triangle command a1's facing signs in the packet (cursor *a0, 0xa0 bytes a
    /// triangle after 0x50: normals at +0x10 / +0x40 / +0x70, positions at +0x20 / +0x50 / +0x80). The three bone
    /// matrices are the first record's (+0x10 / +0x12 / +0x14 of the records at a1 + 0x10, indices into a2) for the
    /// whole command. Per triangle: the normals (w 1) turned by their matrices (3 rows), the positions (w 1) carried
    /// by them (4 rows; 3 rows when the three matrices are one), the face normal (p1 - p0) x (p2 - p1), the corner
    /// normals' blend ((n0 + n1) / 2 + (n0 + n2) / 2) / 2; the packet's +0x2c is -1 when the two point apart
    /// (dot <= 0), else 1. The cursor ends past the block + 0x10; the records' end (a1 + 0x10 + `stride` each)
    /// returned.
    fn facing_signs(&mut self, a0: u32, a1: u32, a2: u32, stride: u32) -> u32 {
        let mut t6 = a1 + 0x10;
        let mut t5 = self.ram.r32(a0);
        let i0 = self.ram.r16(t6 + 0x10) as u32;
        let i1 = self.ram.r16(t6 + 0x12) as u32;
        let i2 = self.ram.r16(t6 + 0x14) as u32;
        let mat = |m: &Self, i: u32| -> [[f32; 4]; 4] { std::array::from_fn(|r| m.ram.rv4((i << 6).wrapping_add(a2) + 0x10 * r as u32)) };
        let mats = [mat(self, i0), mat(self, i1), mat(self, i2)];
        t5 = t5.wrapping_add(0x50);
        let mut v1 = (i0 != i1) as u32;
        if i0 != i2 {
            v1 += 1;
        }
        let mut t4 = self.ram.r8(a1 + 1) as i32;
        if t4 > 0 {
            let rows3 = |m: &[[f32; 4]; 4], v: [f32; 4]| -> [f32; 4] { std::array::from_fn(|c| (m[0][c] * v[0] + m[1][c] * v[1]) + m[2][c] * v[2]) };
            let rows4 = |m: &[[f32; 4]; 4], v: [f32; 4]| -> [f32; 4] { std::array::from_fn(|c| ((m[0][c] * v[0] + m[1][c] * v[1]) + m[2][c] * v[2]) + m[3][c] * v[3]) };
            let add = |a: [f32; 4], b: [f32; 4]| -> [f32; 4] { std::array::from_fn(|i| a[i] + b[i]) };
            let sub = |a: [f32; 4], b: [f32; 4]| -> [f32; 4] { std::array::from_fn(|i| a[i] - b[i]) };
            let half = |a: [f32; 4]| a.map(|c| c * 0.5);
            loop {
                let w1 = |v: [f32; 4]| [v[0], v[1], v[2], 1.0];
                let mut n0 = w1(self.ram.rv4(t5 + 0x10));
                let mut p0 = w1(self.ram.rv4(t5 + 0x20));
                let mut n1 = w1(self.ram.rv4(t5 + 0x40));
                let mut p1 = w1(self.ram.rv4(t5 + 0x50));
                let mut n2 = w1(self.ram.rv4(t5 + 0x70));
                let mut p2 = w1(self.ram.rv4(t5 + 0x80));
                n0 = rows3(&mats[0], n0);
                n1 = rows3(&mats[1], n1);
                n2 = rows3(&mats[2], n2);
                if v1 != 0 {
                    p0 = rows4(&mats[0], p0);
                    p1 = rows4(&mats[1], p1);
                    p2 = rows4(&mats[2], p2);
                } else {
                    p0 = rows3(&mats[0], p0);
                    p1 = rows3(&mats[1], p1);
                    p2 = rows3(&mats[2], p2);
                }
                let e1 = sub(p1, p0);
                let e2 = sub(p2, p1);
                let c = [e1[1] * e2[2] - e2[1] * e1[2], e1[2] * e2[0] - e2[2] * e1[0], e1[0] * e2[1] - e2[0] * e1[1], 0.0];
                let h = half(add(n1, n0));
                let k = half(add(n2, n0));
                let m = half(add(h, k));
                let d = (c[0] * m[0] + c[1] * m[1]) + c[2] * m[2];
                self.ram.wf32(t5 + 0x2c, if d <= 0.0 { -1.0 } else { 1.0 });
                t6 = t6.wrapping_add(stride);
                t4 -= 1;
                t5 = t5.wrapping_add(0xa0);
                if t4 <= 0 {
                    break;
                }
            }
        }
        self.ram.w32(a0, t5.wrapping_add(0x10));
        t6
    }
    // ---- group G6: end

    /// 0x18d0f8: the extra bone a3 of object a0 (a1 its matrices, a2 the frame's data) stepped as a rope of point
    /// masses when its chain's head (the bone record, +0x30 bit 0x8000) is on. The chain's nodes (from the record,
    /// +0x60 the next, +0x30 & 0x7fff 1 the last, +0x32 the matrix index) each move by gravity (the table 0x210540
    /// by the record's +0x64, x the node's +0x20), the record's lift (+0x14 x gp - 0x7cc8) and their velocity
    /// (+0x40); then ten passes: the head pinned to the bone's origin (0x1f4080), each link pulled toward its rest
    /// length (+0x28, by gp - 0x7cc4 of the error, the two ends moved opposite ways), no node above y 0. The
    /// velocities become the moves since the last frame (the parts' +0x80) x the record's +0x18, each node's
    /// origin (w 1) is saved to its part's +0x80, and 0x18b030 finishes the chain. When the head is off (also
    /// after the step), the bone's matrix points from its origin to its parent's (0x1d7400, 0x16ea48, 0x17b0b8)
    /// and its part gets flag 2.
    pub(crate) fn f_18d0f8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let sp = frame_enter(&mut self.ram, 0xf0);
        self.ram.w32(sp + 0x20, a0);
        self.ram.w32(sp + 0x24, a2);
        self.ram.w32(sp + 0x28, a3);
        let s5 = self.ram.r32(a0 + 0x18).wrapping_add(a3.wrapping_mul(0x70));
        let parts = self.ram.r32(a0 + 0x14);
        self.ram.w32(sp + 0x2c, parts);
        self.ram.w32(sp + 0x30, parts.wrapping_add(a3.wrapping_mul(0xb0)));
        let s6 = a1;
        let node_m = |m: &Self, n: u32| s6.wrapping_add(((m.ram.ri16(n + 0x32) as i32) << 6) as u32) + 0x30;
        let last = |m: &Self, n: u32| m.ram.r16(n + 0x30) & 0x7fff == 1;
        if self.ram.r16(s5 + 0x30) & 0x8000 != 0 {
            self.ram.copy(0x001f_4080, s6.wrapping_add(a3 << 6) + 0x30, 16);
            if s5 != 0 {
                // the nodes' free moves
                let s0 = 0x001f_4090;
                let f21 = gpf(&self.ram, 0x7cc8);
                let mut s2 = s5;
                loop {
                    let s1 = node_m(self, s2);
                    let a1 = (((self.ram.ri16(s5 + 0x64) as i32) << 4) as u32).wrapping_add(0x0021_0540);
                    let f12 = self.ram.rf32(s2 + 0x20);
                    self.f_1d75a0(s0, a1, 0, f12);
                    self.f_1d7558(s1, s1, s0);
                    let f0 = self.ram.rf32(s5 + 0x14) * f21 + self.ram.rf32(s1 + 4);
                    self.ram.wf32(s1 + 4, f0);
                    self.ram.wf32(s1 + 0xc, 1.0);
                    self.f_1d7558(s1, s1, s2 + 0x40);
                    if last(self, s2) {
                        break;
                    }
                    s2 = self.ram.r32(s2 + 0x60);
                    if s2 == 0 {
                        break;
                    }
                }
            }
            // ten passes of the links' lengths
            let mut fp = 0;
            loop {
                let m = node_m(self, s5);
                self.ram.copy(m, 0x001f_4080, 16);
                let mut s2 = s5;
                if s5 != 0 {
                    let mut s3 = self.ram.r32(s5 + 0x60);
                    let s4 = sp + 0x10;
                    if s3 != 0 {
                        let f20 = gpf(&self.ram, 0x7cc4);
                        loop {
                            let s1 = node_m(self, s2);
                            let s0 = node_m(self, s3);
                            self.f_1d7570(sp, s0, s1);
                            let d = self.ram.rv4(sp);
                            let len = ((d[0] * d[0] + d[1] * d[1]) + d[2] * d[2]).sqrt();
                            let f0 = (self.ram.rf32(s2 + 0x28) - len) * f20;
                            let q = vu_div(1.0, len);
                            let u = d.map(|c| c * q);
                            self.ram.wv4(s4, u);
                            let u = self.ram.rv4(s4).map(|c| c * f0);
                            self.ram.wv4(s4, u);
                            self.f_1d7570(s1, s1, s4);
                            self.f_1d7558(s0, s0, s4);
                            let at_end = last(self, s3);
                            s2 = s3;
                            if at_end {
                                break;
                            }
                            s3 = self.ram.r32(s2 + 0x60);
                            if s3 == 0 {
                                break;
                            }
                        }
                    }
                    s2 = s5;
                }
                // no node above the floor (y 0)
                while s2 != 0 {
                    let s1 = node_m(self, s2);
                    if 0.0 < self.ram.rf32(s1 + 4) {
                        self.ram.wf32(s1 + 4, 0.0);
                    }
                    if last(self, s2) {
                        break;
                    }
                    s2 = self.ram.r32(s2 + 0x60);
                }
                fp += 1;
                if fp >= 10 {
                    break;
                }
            }
            if s5 != 0 {
                // the velocities from the last frame's origins
                let mut s2 = s5;
                loop {
                    let i = self.ram.ri16(s2 + 0x32) as i32;
                    let a1 = s6.wrapping_add((i << 6) as u32) + 0x30;
                    let s0 = s2 + 0x40;
                    let a2 = parts.wrapping_add((i as u32).wrapping_mul(0xb0)) + 0x80;
                    self.f_1d7570(s0, a1, a2);
                    let f12 = self.ram.rf32(s5 + 0x18);
                    self.f_1d75a0(s0, s0, 0, f12);
                    if last(self, s2) {
                        break;
                    }
                    s2 = self.ram.r32(s2 + 0x60);
                    if s2 == 0 {
                        break;
                    }
                }
                // the origins kept for the next frame
                let mut s2 = s5;
                loop {
                    let s1 = node_m(self, s2);
                    self.ram.wf32(s1 + 0xc, 1.0);
                    let i = self.ram.ri16(s2 + 0x32) as i32 as u32;
                    let p = parts.wrapping_add(i.wrapping_mul(0xb0)) + 0x80;
                    self.ram.copy(p, s1, 16);
                    if last(self, s2) {
                        break;
                    }
                    s2 = self.ram.r32(s2 + 0x60);
                    if s2 == 0 {
                        break;
                    }
                }
            }
            let (x0, x2, x3) = (self.ram.r32(sp + 0x20), self.ram.r32(sp + 0x24), self.ram.r32(sp + 0x28));
            self.f_18b030(x0, s6, x2, x3);
            if self.ram.r16(s5 + 0x30) & 0x8000 != 0 {
                frame_leave(&mut self.ram, sp, 0xf0);
                return;
            }
        }
        // the bone's matrix pointed at its parent
        let s0 = 0x001f_4070;
        let rec = self.ram.r32(sp + 0x24).wrapping_add(self.ram.r32(sp + 0x28).wrapping_mul(0x90));
        let s1 = (self.ram.r32(sp + 0x28) << 6).wrapping_add(s6);
        for k in [0u32, 4, 8] {
            let parent = (self.ram.r32(rec + 8) << 6).wrapping_add(s6);
            let f0 = self.ram.rf32(parent + 0x30 + k) - self.ram.rf32(s1 + 0x30 + k);
            self.ram.wf32(s0 + 0x10 + k, f0);
        }
        self.ram.wf32(s0 + 0x1c, 1.0);
        self.f_1d7400(s0 + 0x10, s0 + 0x10, 0, 0.0);
        self.f_16ea48(s0 + 0x40, s0 + 0x10);
        self.f_17b0b8(s1, s0 + 0x40);
        let p = self.ram.r32(sp + 0x30);
        self.ram.w32(p, self.ram.r32(p) | 2);
        frame_leave(&mut self.ram, sp, 0xf0);
    }

    // ---- the display, the sound banks' files, the monitor's channel, the model drawing

    /// 0x112454: the scan mask for the field drawn next (frame mode): GS SCANMSK (0x22) = 2 when a0 (the field,
    /// 0x1f4215) is on, else 3, sent in a packet of its own. The packet's bookkeeping (the buffer pointers, the GIF
    /// tag's count, the "Gif Size Over" check, the DMA kick 0x11ca8c / 0x1d2460) has no effect for the engine.
    pub(crate) fn f_112454(&mut self, a0: u32) {
        self.gs_regs[0x22] = if a0 != 0 { 2 } else { 3 };
    }

    /// 0x11c0fc: an empty function (the display mode change's hook).
    pub(crate) fn f_11c0fc(&mut self) {}

    /// A file name of the program (device prefix, backslash separators, ";1" version) as the engine's files name it.
    fn w_file_name(&self, a: u32) -> String {
        let n = self.ram.cstr(a);
        let n = n.rsplit(':').next().unwrap_or("").to_string();
        let n = n.split(';').next().unwrap_or("").replace('\\', "/");
        n.trim_start_matches('/').to_string()
    }

    /// 0x11a4dc: the size of the file named at a0 (the disc's table 0x20e4e8 or the device, by the mode gp -
    /// 0x5fe4); 0 when it is missing. No device in the engine: the engine's file of that name gives the size.
    pub(crate) fn f_11a4dc(&mut self, a0: u32) -> u32 {
        let name = self.w_file_name(a0);
        match self.files.read(&name) {
            Some(b) => b.len() as u32,
            None => {
                log::debug!("br3: file {name} not found (0x11a4dc)");
                0
            }
        }
    }

    /// 0x119bf0: the file named at a0 loaded at a1 (from the disc or the host, by the mode gp - 0x5fe4): its size.
    /// No device in the engine: the engine's file of that name is copied (0 and nothing written when missing).
    pub(crate) fn f_119bf0(&mut self, a0: u32, a1: u32) -> u32 {
        let name = self.w_file_name(a0);
        match self.files.read(&name) {
            Some(b) => {
                self.ram.write(a1, &b);
                b.len() as u32
            }
            None => {
                log::debug!("br3: file {name} not found (0x119bf0)");
                0
            }
        }
    }

    /// 0x1c9720: the sound library's IOP thread started (priority a1): the 0x24-byte parameters at a0 (or a zero
    /// first word when a0 is 0) copied to 0x212a68 with bit 0x40000000 set, the thread created (CreateThread, its
    /// id kept at gp - 0x5ecc) and started; 0 on success. No threads in the engine: the id kept is 1 (a created
    /// thread's id is positive) and success reported.
    pub(crate) fn f_1c9720(&mut self, a0: u32, a1: u32) -> u32 {
        let _ = a1;
        if a0 != 0 {
            self.ram.copy(0x0021_2a68, a0, 0x24);
        } else {
            self.ram.w32(0x0021_2a68, 0);
        }
        self.ram.w32(0x0021_2a68, self.ram.r32(0x0021_2a68) | 0x4000_0000);
        self.ram.w32(0x0020_e024, 1);
        0
    }

    /// 0x1d5c08: sceWrite: a2 bytes at a1 written to the file a0 through the IOP's file server (RPC 3): -1 when the
    /// file library is not set up (0x1f9314), else the IOP's count. No IOP in the engine: every byte reported
    /// written; the RPC's buffer (0x214c40..) only feeds the IOP and is left out.
    pub(crate) fn f_1d5c08(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = (a0, a1);
        if self.ram.r32(0x001f_9314) == 0 {
            return u32::MAX;
        }
        a2
    }

    /// 0x170688: the model object a0 drawn now (when the 3D is on, 0x1f427c, and the object and its model are
    /// there): the program's packets (0x1038c4, 0x105774, the VU1 programs) are the engine's 3D draw
    /// (`model_draw_now`).
    pub(crate) fn f_170688(&mut self, a0: u32) {
        self.model_draw_now(a0);
    }
}
