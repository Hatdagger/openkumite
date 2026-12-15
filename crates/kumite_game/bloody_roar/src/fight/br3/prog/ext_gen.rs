//! The PS2 game's helpers outside the fight's code that the fight calls, ported (engine addition): see `prog` for
//! the conventions.
//!
//! State: none (the game's memory; the two engine blocks below are in the RAM too)
//!
//! Groups:
//! - 0x105f58..0x11e788, 0x1d2460, 0x17f78c..0x17f93c: the GS / DMA level (per the 2D library's rules: what they do
//!   to the GS state or the draw list is kept, the packet bookkeeping and the DMA kicks are dropped). 0x11767c (and
//!   the private 0x17e3ac) draw a 3D line strip (triangle strip) of projected vertices; 0x17f78c / 0x17f864 / 0x17f93c
//!   draw the debug shapes (two axes, a triangle, a disc) through them and 0x117290.
//! - 0x121410..0x121b64: rotation matrices and a direction from angles.
//! - 0x1476a8..0x147b80: the camera's requests to the fight (task message 0x800 with a mode in 0x1f4220).
//! - 0x14a218: the script VM's one-operand decoder (the port's `operand1`).
//! - 0x166014..0x1669c0: the fight's debug monitor (per-fighter flags, the motion step mode, its text).
//! - 0x16e2a0..0x170540: the model object helpers (matrix rotations, the pose from the matrices, the root's frame).
//! - 0x171eb4..0x17acdc: the camera's moves, the motion players' copy and flags, debug prints, a tiled sprite row,
//!   the VU0 vertex program (0xa1) that projects a point.
//! - 0x18a5ac..0x18e5cc: the effects / extra bones' helpers.
//! - 0x1c0b78..0x1c9040, 0x1d4c50..0x1d5520: the sound library and its IOP link (no IOP in the engine: an RPC's
//!   reply is all zero, success; a played sound is queued with `play_sound`).
//! - 0x1d7370..0x1d7660: the VU0 math library (sceVu0MulMatrix, Normalize, TransposeMatrix, ScaleVector,
//!   CopyVector, UnitMatrix).
//! - 0x1e73c8..0x1ec3c4: the C library (__divdi3, __floatdisf, __muldi3, __make_dp, __unpack_f, strcpy).
//!
//! Engine blocks in the RAM (above the heap, where the PS2's stack was): `SCRATCH_SP` / `SCRATCH_TOP` a stack for the
//! buffers the program keeps on its stack and passes to other functions; `VU0_VF` / `VU0_Q` the VU0 registers the
//! program leaves for a later call (vf1..vf4 the matrix of the vertex program, Q).

#![allow(clippy::too_many_arguments, clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return)]

use super::super::Machine;
use super::super::draw::Draw2d;

type M4 = [[f32; 4]; 4];
const IDENTITY: M4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// The engine's stack for the program's stack buffers: its pointer, its top.
const SCRATCH_SP: u32 = 0x01ff_fdf8;
const SCRATCH_TOP: u32 = 0x01ff_fd00;
/// The VU0's registers the program reuses across calls: vf0..vf31 (16 bytes each), Q.
const VU0_VF: u32 = 0x01ff_fe00;
const VU0_Q: u32 = 0x01ff_fdf0;

/// The program's sine table pointer (gp - 0x7a1c): 0x4000 floats a turn.
const SINE_TABLE: u32 = 0x0020_c4d4;
/// The memory pool.
const POOL: u32 = 0x001f_4e78;
/// The debug monitor's block (0x1f67a8: +8 the fighter, +0xc flags, +0x10 / +0x14 the motion seen, +0x18 the
/// count of numbers, +0x20 the numbers, +0x420 per-fighter flags, +0x520 the step counter, +0x524 the text).
const MON: u32 = 0x001f_67a8;
/// The sound RPC's buffer and its client.
const RPC_BUF: u32 = 0x0021_2840;
const RPC_CLIENT: u32 = 0x0021_2a40;

fn d(x: u64) -> f64 {
    f64::from_bits(x)
}

/// rows x m as the VU0 computes it (ACC = x * m0, + y * m1, + z * m2, + w * m3).
fn mm(rows: &M4, m: &M4) -> M4 {
    std::array::from_fn(|r| vxm(rows[r], m))
}

/// v x m (VMULAx / VMADDAy / VMADDAz / VMADDw).
fn vxm(v: [f32; 4], m: &M4) -> [f32; 4] {
    std::array::from_fn(|c| ((v[0] * m[0][c] + v[1] * m[1][c]) + v[2] * m[2][c]) + v[3] * m[3][c])
}

/// The game's matrix product 0x16f2c4 (and 0x1d7370) out = mul(a, b): b's rows through a (b x a).
fn g16f2c4(a: &M4, b: &M4) -> M4 {
    mm(b, a)
}

fn add4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| a[k] + b[k])
}

fn sub4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| a[k] - b[k])
}

/// a * t + b * (1 - t) (VMULAx by t, VMADDx by 1 - t).
fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let u = 1.0 - t;
    std::array::from_fn(|k| a[k] * t + b[k] * u)
}

/// VFTOI4 of one field (x 16, truncated, saturated).
fn ftoi4(x: f32) -> i32 {
    (x * 16.0) as i32
}

impl Machine {
    // ---- engine helpers

    pub(super) fn m4(&self, a: u32) -> M4 {
        std::array::from_fn(|r| self.ram.rv4(a + 16 * r as u32))
    }

    fn put_m4(&mut self, a: u32, m: &M4) {
        for (r, row) in m.iter().enumerate() {
            self.ram.wv4(a + 16 * r as u32, *row);
        }
    }

    /// The sine table's entry `i` (masked to the table).
    fn sine_i(&self, i: u32) -> f32 {
        let t = self.ram.r32(SINE_TABLE);
        self.ram.rf32(t.wrapping_add(4 * (i & 0x3fff)))
    }

    /// (cos, sin) of a game angle (0x10000 a turn) as the program looks them up: (a + 2) >> 2.
    fn cos_sin(&self, angle: u32) -> (f32, f32) {
        let i = ((angle as i32).wrapping_add(2) >> 2) as u32;
        (self.sine_i(i.wrapping_add(0x1000)), self.sine_i(i))
    }

    /// The rotation about Y the program builds on its stack (0x16e9c4, 0x1214cc).
    fn rot_y(&self, angle: u32) -> M4 {
        let (c, s) = self.cos_sin(angle);
        let mut r = IDENTITY;
        r[0][0] = c;
        r[0][2] = -s;
        r[2][0] = s;
        r[2][2] = c;
        r
    }

    /// The rotation about X the program builds on its stack (0x16e778, 0x121410).
    fn rot_x(&self, angle: u32) -> M4 {
        let (c, s) = self.cos_sin(angle);
        let mut r = IDENTITY;
        r[1][1] = c;
        r[1][2] = s;
        r[2][1] = -s;
        r[2][2] = c;
        r
    }

    /// `n` bytes of the engine's stack (16-byte aligned): their address.
    fn frame_push(&mut self, n: u32) -> u32 {
        let mut sp = self.ram.r32(SCRATCH_SP);
        if sp == 0 {
            sp = SCRATCH_TOP;
        }
        let a = sp - ((n + 15) & !15);
        self.ram.w32(SCRATCH_SP, a);
        self.ram.fill(a, 0, ((n + 15) & !15) as usize);
        a
    }

    fn frame_pop(&mut self, n: u32) {
        let sp = self.ram.r32(SCRATCH_SP);
        self.ram.w32(SCRATCH_SP, sp + ((n + 15) & !15));
    }

    /// A program function the port has no function for: counted like a stub.
    fn missing(&mut self, addr: u32) {
        self.not_ported(addr);
    }

    /// strcat (0x1ebfc4, whose stub lacks its second argument): the string at `src` appended to the one at `dst`.
    fn strcat_native(&mut self, dst: u32, src: u32) {
        let n = self.strlen_native(dst);
        self.strcpy_native(dst + n, src);
    }

    /// strcpy: the bytes up to and with the NUL.
    fn strcpy_native(&mut self, dst: u32, src: u32) {
        let mut k = 0;
        loop {
            let b = self.ram.r8(src + k);
            self.ram.w8(dst + k, b);
            if b == 0 {
                return;
            }
            k += 1;
        }
    }

    /// strlen (0x1ec4d8).
    fn strlen_native(&self, a: u32) -> u32 {
        let mut k = 0;
        while self.ram.r8(a + k) != 0 {
            k += 1;
        }
        k
    }

    /// memcmp (0x1eb880): the first differing bytes' difference, 0 when equal.
    fn memcmp_native(&self, a: u32, b: u32, n: u32) -> i32 {
        for k in 0..n {
            let (x, y) = (self.ram.r8(a + k), self.ram.r8(b + k));
            if x != y {
                return x as i32 - y as i32;
            }
        }
        0
    }

    /// The VU0 micro program at 0xa1 (the vertex program 0x17ac78 / 0x17acdc / 0x17ad14 start): `v` (w taken as 1)
    /// through the matrix in vf1..vf4, divided by its w; its w the fog (0x1f4820 + 0x1f4824 / w, clamped 0..255);
    /// the result as 12.4 fixed point (vf31) and the clip flags (vi1: status 0xc0, the sticky sign / zero flags of
    /// x, y, z and of 4096 - x, 4096 - y); Q left at 1 / w. The lighting the program also does (vf18, vf29) is not
    /// read back by the EE and is left out.
    pub(super) fn vu0_vertex(&mut self, m: &M4, v: [f32; 4]) -> ([i32; 4], u32) {
        let p: [f32; 4] = std::array::from_fn(|c| ((m[0][c] * v[0] + m[1][c] * v[1]) + m[2][c] * v[2]) + m[3][c]);
        let q = super::ps2_div(1.0, p[3]);
        let fog_a = self.ram.rf32(0x001f_4820);
        let fog_b = self.ram.rf32(0x001f_4824);
        let mut w = fog_a + fog_b * q;
        let (x, y, z) = (p[0] * q, p[1] * q, p[2] * q);
        w = w.min(255.0);
        let mut flags = 0;
        for r in [x, y, z, 4096.0 - x, 4096.0 - y] {
            if r < 0.0 {
                flags |= 0x80;
            }
            if r == 0.0 {
                flags |= 0x40;
            }
        }
        w = w.max(0.0);
        self.ram.wf32(VU0_Q, q);
        ([ftoi4(x), ftoi4(y), ftoi4(z), ftoi4(w)], flags)
    }

    /// The vertex program's matrix (vf1..vf4) as the program left it.
    fn vu0_matrix(&self) -> M4 {
        self.m4(VU0_VF + 0x10)
    }

    pub(super) fn vu0_set_matrix(&mut self, m: &M4) {
        self.put_m4(VU0_VF + 0x10, m);
    }

    /// 0x11767c (`kind` 2) / 0x17e3ac (`kind` 4): `n` points from `pts` (16 bytes each) projected by the view x
    /// projection (0x17acc0 / 0x17ad14) and drawn as a line strip / triangle strip in the colour `rgba` with the
    /// PRIM bits of 0x1f4e10, a point's z offset by a0's high word x 16 (a0 0x100: replaced by it); a primitive is
    /// drawn when its last point and the two before were not clipped (the GS's ADC). A line becomes a quad one pixel
    /// wide, a triangle a quad whose fourth corner repeats the third. The packet's bookkeeping, the "Gif Size Over"
    /// check and the flush are left out.
    fn strip3d(&mut self, a0: u32, pts: u32, n: u32, rgba: u32, kind: u32) {
        let prim = self.ram.r32(0x001f_4e10) | kind;
        let vp = self.m4(0x001f_4590);
        self.vu0_set_matrix(&vp);
        let zoff = ((a0 as i32) >> 31).wrapping_mul(16);
        let mut hist: u32 = 0;
        let mut verts: Vec<([i32; 4], bool)> = Vec::new();
        let count = n as i32;
        let mut i = 0;
        while i < count {
            let v = self.ram.rv4(pts + 16 * i as u32);
            let (mut out, flags) = self.vu0_vertex(&vp, v);
            if a0 & 0x100 == 0 {
                out[2] = zoff.wrapping_add(out[2]);
            } else {
                out[2] = zoff;
            }
            let adc = flags != 0 || hist & 0xc0c0 != 0;
            hist = ((hist << 8) | flags) & 0xffff;
            verts.push((out, adc));
            i += 1;
        }
        let colour = [rgba as u8, (rgba >> 8) as u8, (rgba >> 16) as u8, (rgba >> 24) as u8];
        let halved = self.ram.r8(0x001f_420f) == 0;
        let px = |o: &[i32; 4]| [o[0] as f32 / 16.0, o[1] as f32 / 16.0];
        for k in 0..verts.len() {
            let (o, adc) = verts[k];
            if adc {
                continue;
            }
            if kind == 2 && k >= 1 {
                let (p0, p1) = (px(&verts[k - 1].0), px(&o));
                let (dx, dy) = (p1[0] - p0[0], p1[1] - p0[1]);
                let len = (dx * dx + dy * dy).sqrt();
                let (nx, ny) = if len > 0.0 { (-dy / len * 0.5, dx / len * 0.5) } else { (0.5, 0.0) };
                let xy = [[p0[0] - nx, p0[1] - ny], [p1[0] - nx, p1[1] - ny], [p0[0] + nx, p0[1] + ny], [p1[0] + nx, p1[1] + ny]];
                self.draws.push(Draw2d {
                    shade: None,
                    xy,
                    uv: [[0.0; 2]; 4],
                    tex: None,
                    rgba: colour,
                    tex_alpha: false,
                    z: o[2] as u32,
                    prim,
                    alpha: self.gs_alpha,
                    halved,
                });
            } else if kind == 4 && k >= 2 {
                let (p0, p1, p2) = (px(&verts[k - 2].0), px(&verts[k - 1].0), px(&o));
                self.draws.push(Draw2d {
                    shade: None,
                    xy: [p0, p1, p2, p2],
                    uv: [[0.0; 2]; 4],
                    tex: None,
                    rgba: colour,
                    tex_alpha: false,
                    z: o[2] as u32,
                    prim,
                    alpha: self.gs_alpha,
                    halved,
                });
            }
        }
    }

    // ---- the GS / DMA level

    /// 0x105f58: a DMA request to the VIF1 (started now, or queued in the ring at 0x20e080): DMA bookkeeping and
    /// kick, nothing for the engine.
    pub(crate) fn f_105f58(&mut self, a0: u32, a1: u32) {
        let _ = (a0, a1);
    }

    /// 0x106840: waits for the VIF1 requests to drain, the request count (gp - 0x7ae8) then 0 (the hardware waits
    /// dropped).
    pub(crate) fn f_106840(&mut self) {
        if self.ram.r32(0x0020_c408) != 0 {
            self.ram.w32(0x0020_c408, 0);
        }
    }

    /// 0x10cf30: a model's parts' packets built (0x10cda0 per part with a GS packet, while the set's bit 0 is on).
    pub(crate) fn f_10cf30(&mut self, a0: u32, a1: u32) {
        let model = self.ram.r32(a0 + 0x1c);
        let mut i = 0;
        while i < self.ram.r32(model + 0xc) {
            let part = self.ram.r32(model + 8).wrapping_add(i << 7);
            if self.ram.r32(a0) & 1 == 0 {
                return;
            }
            if self.ram.r32(model + 0x1c) != 0 {
                let a0 = self.ram.r32(part + 0xc);
                self.f_10cda0(a0, part, a1);
            }
            i += 1;
        }
    }

    /// 0x10fc88: the debug text's colour (gp - 0x7ad0) from r, g, b, a.
    pub(crate) fn f_10fc88(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let c = (a3 << 24) | ((a2 & 0xff) << 16) | ((a1 & 0xff) << 8) | (a0 & 0xff);
        self.ram.w32(0x0020_c420, c);
    }

    /// 0x11767c: a 3D line strip of a2 points at a1 in the colour a3 (see `strip3d`). Its a0 and a3 are 64-bit in
    /// the program (a0's high word the z offset, a3's the Q): taken as a0 sign-extended.
    pub(crate) fn f_11767c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.strip3d(a0, a1, a2, a3, 2);
    }

    /// 0x117edc: *a0 = f12 x Q (the VU0's Q left by the last projection) in 12.4 fixed point.
    pub(crate) fn f_117edc(&mut self, a0: u32, a1: u32, f12: f32, f13: f32) {
        let _ = (a1, f13);
        let q = self.ram.rf32(VU0_Q);
        self.ram.wi32(a0, ftoi4(f12 * q));
    }

    /// 0x117efc: *a0 = f12 x Q, *a1 = f13 x Q in 12.4 fixed point.
    pub(crate) fn f_117efc(&mut self, a0: u32, a1: u32, f12: f32, f13: f32) {
        let q = self.ram.rf32(VU0_Q);
        let (x, y) = (f12 * q, f13 * q);
        self.ram.wi32(a0, ftoi4(x));
        self.ram.wi32(a1, ftoi4(y));
    }

    /// 0x11ca3c: waits for the second DMA path's requests to drain (0x106954), its count (gp - 0x7ae0) then 0.
    pub(crate) fn f_11ca3c(&mut self) {
        if self.ram.r32(0x0020_c410) != 0 {
            self.ram.w32(0x0020_c410, 0);
        }
    }

    /// 0x11ca8c: the packet buffer closed and sent, the next one of the ring made current (0x1f444c, 0x1f4444):
    /// packet bookkeeping and DMA kick, nothing for the engine.
    pub(crate) fn f_11ca8c(&mut self) {}

    /// 0x11cf54: the half-word at 0x1f405e set.
    pub(crate) fn f_11cf54(&mut self, a0: u32) {
        self.ram.w16(0x001f_405e, a0 as u16);
    }

    /// 0x11e788: the frame's end: the sound's frame, the vsync wait (repeated 0x1f4213 times unless 0x1f4058), the
    /// frame counter (0x1f4204), the double buffer's index (0x1f420c), the display's frame buffer heights
    /// (0x1f4258 / 0x1f425c), the frame statistics (0x1f4216 / 0x1f4217), the pads read. The hardware's part (the
    /// timer, the vsync, the display registers, the sound frame, the pads, the debug text) is the engine's frame and
    /// left out; the field (0x1f4215) alternates as the interlaced display's does; the display mode change
    /// (0x1f430c 0x10: 0x11c0fc, 0x11dce4) and the frame mode's scan mask (0x112454).
    pub(crate) fn f_11e788(&mut self) {
        self.ram.w16(0x001f_4300, 0);
        self.ram.w16(0x001f_4302, 0);
        if self.ram.ri8(0x001f_420f) != 0 {
            let field = self.ram.ri8(0x001f_4215) as i32 as u32;
            self.f_112454(field);
            self.f_11c2d8();
        }
        loop {
            self.ram.w8(0x001f_4214, 1);
            self.ram.w8(0x001f_4214, 0);
            let field = self.ram.r8(0x001f_4215) ^ 1;
            self.ram.w8(0x001f_4215, field);
            self.ram.w32(0x001f_4204, self.ram.r32(0x001f_4204).wrapping_add(1));
            let buf = self.ram.r8(0x001f_420c) ^ 1;
            self.ram.w8(0x001f_420c, buf);
            if self.ram.r16(0x001f_430c) & 0x10 != 0 {
                self.f_11c0fc();
                let mode = (self.ram.r16(0x001f_430c) & 0xf) as u32;
                self.f_11dce4(mode, u32::MAX);
                self.f_1d2460();
            }
            self.f_1d2460();
            let buf = self.ram.r8(0x001f_420c);
            let v = if buf == 0 { self.ram.r32(0x001f_4850) } else { self.ram.r32(0x001f_4878) };
            self.ram.w32(0x001f_4258, (v & 0x1ff) << 5);
            let v = if buf == 0 { self.ram.r64(0x001f_48a0) } else { self.ram.r64(0x001f_4a10) } as u32;
            self.ram.w32(0x001f_425c, (v & 0x1ff) << 5);
            if self.ram.ri16(0x001f_4058) != 0 {
                break;
            }
            let n = self.ram.r8(0x001f_4213).wrapping_sub(1);
            self.ram.w8(0x001f_4213, n);
            if n == 0 {
                break;
            }
        }
        let f = self.ram.r8(0x001f_4217) & 0xfe;
        self.ram.w8(0x001f_4217, f);
        if self.ram.ri8(0x001f_4216) >= 2 {
            self.ram.w8(0x001f_4217, f | 1);
        }
        self.ram.w8(0x001f_4216, 0);
        self.ram.w8(0x001f_4213, self.ram.r8(0x001f_4212));
    }

    /// 0x1d2460: a kernel call (0x64, the data cache flush): nothing for the engine.
    pub(crate) fn f_1d2460(&mut self) {}

    /// 0x17f78c: the debug axes of matrix a1: the line strip origin, origin + f12 along row 2, origin + f13 along
    /// row 1 (through the global vector 0x1f4070), origin; in the colour a2.
    pub(crate) fn f_17f78c(&mut self, a0: u32, a1: u32, a2: u32, f12: f32, f13: f32) {
        let sp = self.debug_axes(a1, f12, f13);
        self.f_11767c(a0, sp, 4, a2);
        self.frame_pop(0x40);
    }

    /// 0x17f864: as 0x17f78c, drawn as a triangle strip (0x17e3ac).
    pub(crate) fn f_17f864(&mut self, a0: u32, a1: u32, a2: u32, f12: f32, f13: f32) {
        let sp = self.debug_axes(a1, f12, f13);
        self.strip3d(a0, sp, 4, a2, 4);
        self.frame_pop(0x40);
    }

    /// 0x17f78c / 0x17f864's four points on the engine's stack.
    fn debug_axes(&mut self, m: u32, f12: f32, f13: f32) -> u32 {
        let sp = self.frame_push(0x40);
        let mat = self.m4(m);
        let origin = self.ram.rv4(m + 0x30);
        self.ram.wv4(sp, origin);
        let v = vxm3(&mat, [0.0, 0.0, f12, 0.0]);
        self.ram.wv4(sp + 0x10, add4(origin, v));
        self.ram.wv4(0x001f_4070, [0.0; 4]);
        self.ram.wf32(0x001f_4074, f13);
        let g = self.ram.rv4(0x001f_4070);
        let v = vxm3(&mat, g);
        self.ram.wv4(sp + 0x20, add4(origin, v));
        self.ram.copy(sp + 0x30, sp, 16);
        sp
    }

    /// 0x17f93c: the debug disc of radius 50 about matrix a1's origin raised by f12 (through 0x1f4070): sixteen
    /// triangles from the centre (0x117290) and its rim (0x17ea30, not ported).
    pub(crate) fn f_17f93c(&mut self, a0: u32, a1: u32, a2: u64, a3: u32, f12: f32) {
        let sp = self.frame_push(0x120);
        for k in 0..0x12u32 {
            self.ram.wv4(sp + 16 * k, [0.0; 4]);
        }
        let k = self.ram.rf32(0x0020_c1dc);
        for i in 0..0x11i32 {
            let a = ((i - ((if i < 0 { i + 15 } else { i }) >> 4) * 16) as f32 * 360.0 * 0.0625 * k) as i32;
            let idx = (a.wrapping_add(2) >> 2) as u32;
            let x = (self.sine_i(idx.wrapping_add(0x1000)) as f64 * 50.0) as i32;
            let z = (self.sine_i(idx) as f64 * 50.0) as i32;
            let p = sp + 16 * (i as u32 + 1);
            self.ram.wf32(p, x as f32);
            self.ram.wf32(p + 8, z as f32);
        }
        self.ram.copy(0x001f_4070, a1 + 0x30, 16);
        self.ram.wf32(0x001f_4074, f12 + self.ram.rf32(0x001f_4074));
        let g = self.ram.rv4(0x001f_4070);
        for k in 0..0x12u32 {
            let v = self.ram.rv4(sp + 16 * k);
            self.ram.wv4(sp + 16 * k, add4(v, g));
        }
        for i in 0..0x10u32 {
            self.f_117290(a0, sp, sp + 0x10 + 16 * i, a3);
        }
        let _ = a2;
        self.missing(0x17ea30);
        self.frame_pop(0x120);
    }

    // ---- rotations

    /// 0x121410: a0 = a1 x the rotation about X by the angle a2 (four rows).
    pub(crate) fn f_121410(&mut self, a0: u32, a1: u32, a2: u32) {
        let r = self.rot_x(a2);
        for i in 0..4 {
            let v = self.ram.rv4(a1 + 16 * i);
            self.ram.wv4(a0 + 16 * i, vxm(v, &r));
        }
    }

    /// 0x1214cc: a0 = a1 x the rotation about Y by the angle a2 (four rows).
    pub(crate) fn f_1214cc(&mut self, a0: u32, a1: u32, a2: u32) {
        let r = self.rot_y(a2);
        for i in 0..4 {
            let v = self.ram.rv4(a1 + 16 * i);
            self.ram.wv4(a0 + 16 * i, vxm(v, &r));
        }
    }

    /// 0x121b64: the direction and twist (a part's rotation form) at a0 from the angles vector at a1 (scaled by
    /// gp - 0x7fa4 to game angles, 0x1218e0): (sin x sin y, cos x, -sin x cos y, twist in degrees). The program's a1
    /// (the input) was missing from the generated signature.
    pub(crate) fn f_121b64(&mut self, a0: u32, a1: u32) {
        let k = self.ram.rf32(0x0020_bf4c);
        let v = self.ram.rv4(a1);
        let ang: [i32; 4] = std::array::from_fn(|i| (v[i] * k) as i32);
        let t = self.ram.r32(SINE_TABLE);
        let i0 = (ang[0] as u32).wrapping_add(2);
        let f2 = self.ram.rf32(t.wrapping_add(i0 & 0xfffc));
        let c0 = self.sine_i((((i0 as i32) >> 2) as u32).wrapping_add(0x1000));
        self.ram.wf32(a0 + 4, c0);
        let i1 = ((ang[1].wrapping_add(2)) >> 2) as u32;
        self.ram.wf32(a0 + 8, -f2 * self.sine_i(i1.wrapping_add(0x1000)));
        self.ram.wf32(a0, f2 * self.sine_i(i1));
        self.ram.wf32(a0 + 0xc, ang[2] as f32 * 0.005_493_164);
    }

    // ---- the camera's requests

    /// 0x1476a8: camera request 0x19 for the fighter a0 (message 0x800).
    pub(crate) fn f_1476a8(&mut self, a0: u32) {
        self.ram.w32(0x001f_4240, a0);
        self.ram.w32(0x001f_421c, 0);
        self.ram.w32(0x001f_4220, 0x19);
        self.f_124d98(0x800, 1);
    }

    /// The camera's shake record of the stage's camera (0x1f54f4 +0x2c, +0xd0..): on, mode 2, the strength and the
    /// point a1, its ranges.
    fn camera_shake(&mut self, at: u32, k: u32, x: u32, y: u32, z: u32) {
        let c = self.ram.r32(self.ram.r32(0x001f_54f4) + 0x2c);
        let v1 = c + 0xd0;
        self.ram.w32(c + 0xd0, 1);
        self.ram.w16(v1 + 4, 2);
        self.ram.w16(v1 + 6, 0);
        self.ram.wf32(v1 + 8, 1.0);
        self.ram.w32(v1 + 0xc, self.ram.r32(k));
        self.ram.copy(c + 0xe0, at, 16);
        self.ram.w32(v1 + 0x20, x);
        self.ram.w32(v1 + 0x24, y);
        self.ram.w32(v1 + 0x28, z);
        self.ram.wf32(v1 + 0x2c, 200.0);
        self.ram.w32(v1 + 0x30, 0);
        self.ram.w32(v1 + 0x34, 0);
        self.ram.w32(v1 + 0x38, 0);
        self.ram.wf32(v1 + 0x3c, 400.0);
    }

    /// 0x1476e0: unless the fighter a0 or its opponent has flag 0x40 (+0x130): camera request 0x15 at the point a1
    /// with the direction of the angles a2 / a3 (0x121170 into 0x1f4080), and the stage camera's shake.
    pub(crate) fn f_1476e0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        if self.ram.r32(a0 + 0x130) & 0x40 != 0 {
            return;
        }
        if self.ram.r32(self.ram.r32(a0 + 0x24) + 0x130) & 0x40 != 0 {
            return;
        }
        self.ram.w32(0x001f_4240, a0);
        self.ram.copy(0x001f_4070, a1, 16);
        let (x, y) = (a2.wrapping_add(0x4000).wrapping_neg(), a3.wrapping_add(0x4000).wrapping_neg());
        self.f_121170(0x001f_4080, x, y, 0.0);
        self.ram.w32(0x001f_421c, 0);
        self.ram.w32(0x001f_4220, 0x15);
        self.f_124d98(0x800, 1);
        let k = self.ram.r32(0x0020_c054);
        self.camera_shake(a1, 0x0020_c050, k, self.ram.r32(0x0020_c058), k);
    }

    /// 0x1477f4: unless the fighter a0 or its opponent has flag 0x40: camera request 10 (a4 the program's t0 into
    /// 0x1f4234), then request 6 (versus mode 0x1f4bea with the opponent's state +0x7f4 0xc or 2) or 0x13 with the
    /// reversed direction of the angles a2 / a3, and the stage camera's shake.
    pub(crate) fn f_1477f4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        if self.ram.r32(a0 + 0x130) & 0x40 != 0 {
            return;
        }
        if self.ram.r32(self.ram.r32(a0 + 0x24) + 0x130) & 0x40 != 0 {
            return;
        }
        self.ram.w32(0x001f_4234, a4);
        self.ram.w32(0x001f_4240, a0);
        self.ram.copy(0x001f_4070, a1, 16);
        self.ram.w32(0x001f_421c, 0);
        self.ram.w32(0x001f_4220, 10);
        self.f_124d98(0x800, 1);
        let state = self.ram.r32(self.ram.r32(a0 + 0x24) + 0x7f4);
        let mode = if self.ram.ri16(0x001f_4bea) != 0 && (state == 0xc || state == 2) { 6 } else { 0x13 };
        self.ram.w32(0x001f_4228, a4);
        self.ram.w32(0x001f_4240, a0);
        self.ram.copy(0x001f_4070, a1, 16);
        let (x, y) = (a2.wrapping_add(0x4000).wrapping_neg(), a3.wrapping_add(0x4000).wrapping_neg());
        self.f_121170(0x001f_4080, x, y, 0.0);
        let v = self.ram.rv4(0x001f_4080).map(|c| -c);
        self.ram.wv4(0x001f_4080, v);
        self.ram.w32(0x001f_421c, 0);
        self.ram.w32(0x001f_4220, mode);
        self.f_124d98(0x800, 1);
        self.camera_shake(a1, 0x0020_c05c, 0x3f80_0000, self.ram.r32(0x0020_c060), self.ram.r32(0x0020_c064));
    }

    /// 0x147a24: camera request 0xb at the point a1 with the direction of the angles a2 / a3, and the stage camera's
    /// shake.
    pub(crate) fn f_147a24(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.ram.copy(0x001f_4070, a1, 16);
        let (x, y) = (a2.wrapping_add(0x4000).wrapping_neg(), a3.wrapping_add(0x4000).wrapping_neg());
        self.f_121170(0x001f_4080, x, y, 0.0);
        self.ram.w32(0x001f_4240, a0);
        self.ram.w32(0x001f_421c, 0);
        self.ram.w32(0x001f_4220, 0xb);
        self.f_124d98(0x800, 1);
        self.camera_shake(a1, 0x0020_c068, self.ram.r32(0x0020_c06c), self.ram.r32(0x0020_c070), 0x3f80_0000);
    }

    /// 0x147b24: camera request 0xb at the point a1 with the direction (0, 1, 0, 1).
    pub(crate) fn f_147b24(&mut self, a0: u32, a1: u32) {
        self.ram.w32(0x001f_4240, a0);
        self.ram.w32(0x001f_421c, 0);
        self.ram.w32(0x001f_4220, 0xb);
        self.ram.copy(0x001f_4070, a1, 16);
        self.ram.w32(0x001f_4080, 0);
        self.ram.wf32(0x001f_4084, 1.0);
        self.ram.w32(0x001f_4088, 0);
        self.ram.wf32(0x001f_408c, 1.0);
        self.f_124d98(0x800, 1);
    }

    /// 0x147b80: nothing (an empty function).
    pub(crate) fn f_147b80(&mut self) {}

    /// 0x14a218: the script instruction at a3's one operand (the port's `operand1`): its address into *a2, the next
    /// instruction's address returned.
    pub(crate) fn f_14a218(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let (a, next) = self.operand1(a0, a1, a3);
        self.ram.w32(a2, a);
        next
    }

    // ---- the debug monitor

    /// 0x166014: the monitor's flags of fighter a0 |= a1.
    pub(crate) fn f_166014(&mut self, a0: u32, a1: u32) {
        let p = a0.wrapping_add(MON + 0x420);
        self.ram.w8(p, self.ram.r8(p) | a1 as u8);
    }

    /// 0x166034: the monitor's flags of fighter a0 &= !a1.
    pub(crate) fn f_166034(&mut self, a0: u32, a1: u32) {
        let p = a0.wrapping_add(MON + 0x420);
        self.ram.w8(p, self.ram.r8(p) & !(a1 as u8));
    }

    /// 0x16605c: the monitor's flags of fighter a0 & a1.
    pub(crate) fn f_16605c(&mut self, a0: u32, a1: u32) -> u32 {
        self.ram.r8(MON.wrapping_add(a0) + 0x420) as u32 & (a1 & 0xff)
    }

    /// 0x166078: 1 when the monitor is on (bit 0), a0 is the fighter it watches (+4) and (bit 0x20 or) the motion
    /// it saw (+0x234) is the same.
    pub(crate) fn f_166078(&mut self, a0: u32) -> u32 {
        let f = self.ram.r32(MON + 0xc);
        if f & 1 == 0 || a0 == 0 {
            return 0;
        }
        if self.ram.r32(MON + 8) != self.ram.ri16(a0 + 4) as i32 as u32 {
            return 0;
        }
        if f & 0x20 == 0 && self.ram.r32(a0 + 0x234) != self.ram.r32(MON + 0x10) {
            return 0;
        }
        1
    }

    /// 0x1660d0: 1 when the monitor's bit 0x80 is on and a0 is the fighter it watches.
    pub(crate) fn f_1660d0(&mut self, a0: u32) -> u32 {
        if self.ram.r32(MON + 0xc) & 0x80 == 0 || a0 == 0 {
            return 0;
        }
        (self.ram.r32(MON + 8) == self.ram.ri16(a0 + 4) as i32 as u32) as u32
    }

    /// 0x16610c: the number a0's index in the monitor's sorted list (after the pending step frames, 0x166350),
    /// inserted when new.
    pub(crate) fn f_16610c(&mut self, a0: u32) -> u32 {
        self.monitor_wait();
        let list = MON + 0x20;
        let count = self.ram.ri32(MON + 0x18);
        let mut i = 0i32;
        while i < count {
            if self.ram.r32(list + 4 * i as u32) == a0 {
                return i as u32;
            }
            i += 1;
        }
        self.ram.wi32(MON + 0x18, self.ram.ri32(MON + 0x18).wrapping_add(1));
        self.ram.w32(MON + 4 * i as u32 + 0x20, a0);
        let mut k = 0i32;
        while k < self.ram.ri32(MON + 0x18) - 1 {
            if a0 < self.ram.r32(list + 4 * k as u32) {
                let mut j = self.ram.ri32(MON + 0x18) - 1;
                while k < j {
                    let v = self.ram.r32(list + 4 * (j - 1) as u32);
                    self.ram.w32(list + 4 * j as u32, v);
                    j -= 1;
                }
                self.ram.w32(list + 4 * k as u32, a0);
                return k as u32;
            }
            k += 1;
        }
        k as u32
    }

    /// 0x166350: while the monitor's step counter is negative, a frame's end (0x11e788) per step.
    fn monitor_wait(&mut self) {
        let mut v = self.ram.ri32(MON + 0x520);
        while v < 0 {
            self.ram.wi32(MON + 0x520, v + 1);
            self.f_11e788();
            v = self.ram.ri32(MON + 0x520);
        }
    }

    /// 0x16622c: the monitor's step mode (0x1662b0: a new motion of the watched fighter stops it for 10 frames), its
    /// flags & 0x30.
    pub(crate) fn f_16622c(&mut self) -> u32 {
        let fighter = self.ram.r32(0x001f_5288 + 0x270 + 4 * self.ram.r32(MON + 8));
        let f = self.ram.r32(MON + 0xc);
        if f & 0x81 != 0 {
            let mut go = true;
            if f & 0x20 != 0 {
                if f & 0x40 == 0 {
                    go = true;
                } else {
                    if self.ram.r32(MON + 0x10) != self.ram.r32(fighter + 0x234) {
                        self.ram.w32(MON + 0xc, f & !0x40);
                    }
                    go = self.ram.r32(MON + 0xc) & 0x40 == 0;
                }
            } else if self.ram.r32(MON + 0xc) & 0x40 != 0 {
                go = false;
            }
            if go {
                self.ram.wi32(MON + 0x520, -10);
                if self.ram.r32(MON + 0xc) & 0x20 != 0 {
                    self.ram.w32(MON + 0x10, self.ram.r32(fighter + 0x234));
                }
                self.ram.w32(MON + 0x14, self.ram.r32(fighter + 0x220));
                self.ram.w32(MON + 0xc, self.ram.r32(MON + 0xc) | 0x40);
            }
        }
        self.ram.r32(MON + 0xc) & 0x30
    }

    /// 0x16639c: the debug text's position saved (0x1f4c14, 0x1f4c0a, 0x1f4c16 into gp - 0x5f6e / - 0x5f70 /
    /// - 0x5f6c), set to the screen's offset + (a0, a1) (0x10fe78), its colour white.
    pub(crate) fn f_16639c(&mut self, a0: u32, a1: u32) {
        let (x, y) = (a0 as i16 as i32, a1 as i16 as i32);
        self.ram.w16(0x0020_df82, self.ram.r16(0x001f_4c14));
        self.ram.w16(0x0020_df80, self.ram.r16(0x001f_4c0a));
        self.ram.w16(0x0020_df84, self.ram.r16(0x001f_4c16));
        let px = (self.ram.ri16(0x001f_41b8) as i32).wrapping_add(x);
        let py = (self.ram.ri16(0x001f_41ba) as i32).wrapping_add(y);
        self.ram.w16(0x001f_4c14, px as u16);
        self.ram.w16(0x001f_4c0a, px as u16);
        self.ram.w16(0x001f_4c16, py as u16);
        self.f_10fc88(0xff, 0xff, 0xff, 0x80);
    }

    /// 0x166410: the debug text's position restored, its colour white.
    pub(crate) fn f_166410(&mut self) {
        self.ram.w16(0x001f_4c14, self.ram.r16(0x0020_df82));
        self.ram.w16(0x001f_4c0a, self.ram.r16(0x0020_df80));
        self.ram.w16(0x001f_4c16, self.ram.r16(0x0020_df84));
        self.f_10fc88(0xff, 0xff, 0xff, 0x80);
    }

    /// 0x166548: the string a0 copied into the monitor's text when its step counter was negative (counter 0), else
    /// appended.
    pub(crate) fn f_166548(&mut self, a0: u32) {
        let text = self.ram.r32(MON + 0x524);
        if self.ram.ri32(MON + 0x520) < 0 {
            self.ram.w32(MON + 0x520, 0);
            self.f_1ec3c4(text, a0);
        } else {
            self.strcat_native(text, a0);
        }
    }

    /// 0x16658c: the monitor's step: pad bit 0x40 (0x1f4d3c) with the counter at 0 restarts it at 10 (0), else the
    /// counter counts down (1).
    pub(crate) fn f_16658c(&mut self) -> u32 {
        let v = self.ram.ri32(MON + 0x520);
        if self.ram.r16(0x001f_4d3c) & 0x40 != 0 && v == 0 {
            self.ram.wi32(MON + 0x520, 10);
            return 0;
        }
        if v != 0 {
            self.ram.wi32(MON + 0x520, v - 1);
        }
        1
    }

    /// 0x166944: when the monitor's channel (gp - 0x6d24) is open and bit 2 on: bit 4 set, the number a0's index + 1
    /// in its list (-1 none); else 0.
    pub(crate) fn f_166944(&mut self, a0: u32) -> u32 {
        if self.ram.ri32(0x0020_d1cc) < 0 || self.ram.r32(MON + 0xc) & 2 == 0 {
            return 0;
        }
        self.ram.w32(MON + 0xc, self.ram.r32(MON + 0xc) | 4);
        let count = self.ram.ri32(MON + 0x18);
        for i in 0..count.max(0) {
            if self.ram.r32(MON + 0x20 + 4 * i as u32) == a0 {
                return (i + 1) as u32;
            }
        }
        u32::MAX
    }

    /// 0x1669c0: the fighter a0's line ("..." or with a marker when its monitor flag 1 is on) appended to the string
    /// a1, sent to the monitor's channel (0x1d5c08).
    pub(crate) fn f_1669c0(&mut self, a0: u32, a1: u32) {
        let buf = self.frame_push(0x20);
        let fmt = if self.ram.r8(MON.wrapping_add(a0) + 0x420) & 1 == 0 { 0x0020_1cc8 } else { 0x0020_1cd8 };
        self.f_1ebd30(buf, fmt, [a0, 0, 0, 0, 0, 0]);
        self.strcat_native(a1, buf);
        let n = self.strlen_native(a1);
        let fd = self.ram.r32(0x0020_d1cc);
        self.f_1d5c08(fd, a1, n);
        self.frame_pop(0x20);
    }

    // ---- the model objects

    /// 0x16e2a0: object a0's two matrices and its first a2 motion slots' matrices and parts copied from object a1.
    pub(crate) fn f_16e2a0(&mut self, a0: u32, a1: u32, a2: u32) {
        self.ram.copy(a0 + 0x30, a1 + 0x30, 0x40);
        self.ram.copy(a0 + 0x70, a1 + 0x70, 0x40);
        let mut i = 0i32;
        while i < a2 as i32 {
            let s = self.f_16e40c(a1, i as u32);
            let t = self.f_16e40c(a0, i as u32);
            let dm = (t << 6).wrapping_add(self.ram.r32(a0 + 0x1c));
            let sm = (s << 6).wrapping_add(self.ram.r32(a1 + 0x1c));
            self.ram.copy(dm, sm, 0x40);
            let dp = t.wrapping_mul(0xb0).wrapping_add(self.ram.r32(a0 + 0x14));
            let sp = s.wrapping_mul(0xb0).wrapping_add(self.ram.r32(a1 + 0x14));
            self.ram.copy(dp, sp, 0xb0);
            i += 1;
        }
    }

    /// 0x16e778: a0 = the rotation about X by the angle a2 x a1.
    pub(crate) fn f_16e778(&mut self, a0: u32, a1: u32, a2: u32) {
        let r = self.rot_x(a2);
        let a = self.m4(a1);
        self.put_m4(a0, &g16f2c4(&a, &r));
    }

    /// 0x16e9c4: a0 = the rotation about Y by the angle a2 x a1.
    pub(crate) fn f_16e9c4(&mut self, a0: u32, a1: u32, a2: u32) {
        let r = self.rot_y(a2);
        let a = self.m4(a1);
        self.put_m4(a0, &g16f2c4(&a, &r));
    }

    /// 0x16ea48: a part's rotation matrix a0 from its direction and twist a1: +Y swung onto the direction, then
    /// turned by the twist (degrees, 0x16e9c4).
    pub(crate) fn f_16ea48(&mut self, a0: u32, a1: u32) {
        self.put_m4(a0, &IDENTITY);
        let v = self.ram.rv4(a1);
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let q = super::ps2_div(1.0, len);
        self.ram.wf32(VU0_Q, q);
        self.ram.wv4(a0 + 0x10, [v[0] * q, v[1] * q, v[2] * q, 0.0]);
        self.ram.w32(a0 + 0x1c, 0);
        let f1 = self.ram.rf32(a0 + 0x18);
        let f5 = f1 * f1;
        let f4 = self.ram.rf32(a0 + 0x10);
        let f6 = f4 * f4;
        let f3 = f5 + f6;
        if f3 != self.ram.rf32(a0 + 0x1c) {
            let f2 = self.ram.rf32(a0 + 0x14);
            let k = (1.0 - f2) / f3;
            self.ram.wf32(a0, f5 * k + f2);
            self.ram.wf32(a0 + 4, -f4);
            let nf1 = -f1;
            let t = nf1 * f4 * k;
            self.ram.wf32(a0 + 8, t);
            self.ram.wf32(a0 + 0x20, t);
            self.ram.wf32(a0 + 0x24, nf1);
            self.ram.wf32(a0 + 0x28, f6 * k + f2);
        }
        let tw = self.ram.rf32(a1 + 0xc);
        if tw != 0.0 {
            let angle = (tw * self.ram.rf32(0x0020_c118)) as i32;
            self.f_16e9c4(a0, a0, angle as u32);
        }
    }

    /// 0x16f7f4: the object's matrices from its parts' local matrices as they are (no part recomputed): the parts
    /// through the object's two matrices and the model's part matrices; or the bones' chain (the root through the
    /// object, the extra root matrix +0x24; a bone's origin from its parent), then the skin entries' origins blended.
    pub(crate) fn f_16f7f4(&mut self, a0: u32) {
        let o = a0;
        let model = self.ram.r32(self.ram.r32(o + 0x10) + 0x1c);
        let mut out = self.ram.r32(o + 0x1c);
        if self.ram.r32(model + 0x1c) == 0 {
            let mut tp = self.ram.r32(model + 8);
            let mut p = self.ram.r32(o + 0x14);
            let mut i = 0u32;
            while i < self.ram.r32(model + 0xc) {
                let t = g16f2c4(&self.m4(o + 0x30), &self.m4(o + 0x70));
                let t = g16f2c4(&t, &self.m4(p + 0x10));
                let r = g16f2c4(&self.m4(tp + 0x10), &t);
                self.put_m4(out, &r);
                i += 1;
                tp += 0x80;
                out += 0x40;
                p += 0xb0;
            }
            return;
        }
        let mut i = 0u32;
        while i < self.ram.r32(self.ram.r32(self.ram.r32(o + 0x10) + 0x1c) + 0x1c) {
            let b = self.ram.r32(self.ram.r32(self.ram.r32(o + 0x10) + 0x1c) + 0x18) + 0x90 * i;
            let index = self.ram.r32(b + 4);
            let part = index.wrapping_mul(0xb0).wrapping_add(self.ram.r32(o + 0x14));
            if index.wrapping_add(self.ram.r32(b + 8)) != 0 {
                let t = g16f2c4(&self.m4(b + 0x10), &self.m4(part + 0x10));
                let pm = (self.ram.r32(b + 8) << 6).wrapping_add(self.ram.r32(o + 0x1c));
                let r = g16f2c4(&self.m4(pm), &t);
                self.put_m4(out, &r);
                let pm = (self.ram.r32(b + 8) << 6).wrapping_add(self.ram.r32(o + 0x1c));
                let m = self.m4(pm);
                let v = vxm(self.ram.rv4(b + 0x40), &m);
                self.ram.wv4(part + 0x90, v);
            } else {
                let t = g16f2c4(&self.m4(o + 0x30), &self.m4(o + 0x70));
                let t = g16f2c4(&t, &self.m4(part + 0x10));
                let r = g16f2c4(&self.m4(b + 0x10), &t);
                self.put_m4(out, &r);
                let extra = self.ram.r32(o + 0x24);
                if extra != 0 {
                    let r = g16f2c4(&self.m4(extra), &self.m4(out));
                    self.put_m4(out, &r);
                }
                self.ram.copy(part + 0x90, out + 0x30, 16);
            }
            i += 1;
            out += 0x40;
        }
        let mut i = 0u32;
        while i < self.ram.r32(self.ram.r32(self.ram.r32(o + 0x10) + 0x1c) + 0x24) {
            let s = (i << 5).wrapping_add(self.ram.r32(self.ram.r32(self.ram.r32(o + 0x10) + 0x1c) + 0x20));
            let mode = self.ram.ri16(s + 6) as i32 as u32;
            let mats = self.ram.r32(o + 0x1c);
            let parts = self.ram.r32(o + 0x14);
            let row3 = |m: &Self, k: u32| m.ram.rv4(((m.ram.ri16(s + k) as i32 as u32) << 6).wrapping_add(mats) + 0x30);
            let origin = |m: &Self, k: u32| m.ram.rv4((m.ram.ri16(s + k) as i32 as u32).wrapping_mul(0xb0).wrapping_add(parts) + 0x90);
            let w = |m: &Self, k: u32| m.ram.rf32(s + k);
            let v = match mode {
                0 | 1 => Some(lerp4(row3(self, 8), origin(self, 8), w(self, 0x14))),
                2 => Some(lerp4(row3(self, 0xa), origin(self, 0xa), w(self, 0x18))),
                4 => Some(lerp4(row3(self, 0xc), origin(self, 0xc), w(self, 0x1c))),
                3 | 5 | 6 => {
                    let (k0, k1, w0, w1) = match mode {
                        3 => (8, 0xa, w(self, 0x14), w(self, 0x18)),
                        5 => (8, 0xc, w(self, 0x14), w(self, 0x1c)),
                        _ => (0xa, 0xc, w(self, 0x18), w(self, 0x1c)),
                    };
                    let t = w0 / (w0 + w1);
                    Some(lerp4(row3(self, k0), row3(self, k1), t))
                }
                7 => {
                    let f1 = w(self, 0x14) + w(self, 0x18);
                    let t = w(self, 0x14) / f1;
                    let a = lerp4(row3(self, 8), row3(self, 0xa), t);
                    self.ram.wv4(out + 0x30, a);
                    let a = self.ram.rv4(out + 0x30);
                    Some(lerp4(a, row3(self, 0xc), f1))
                }
                _ => None,
            };
            if let Some(v) = v {
                self.ram.wv4(out + 0x30, v);
            }
            i += 1;
            out += 0x40;
        }
    }

    /// 0x1701ac: the object's root matrix (part 0, its local matrix rebuilt first unless `keep`): the part through
    /// the object's two matrices and the model's first part (or bone, then the extra root matrix); part 0's flag 4
    /// set.
    fn model_root_1701ac(&mut self, o: u32, keep: u32) {
        let p = self.ram.r32(o + 0x14);
        if keep == 0 {
            self.f_16ea48(p + 0x10, p + 0x70);
            // 0x16e968: the rows scaled
            for k in 0..3u32 {
                let s = self.ram.rf32(p + 0x60 + 4 * k);
                let r = self.ram.rv4(p + 0x10 + 16 * k).map(|x| x * s);
                self.ram.wv4(p + 0x10 + 16 * k, r);
            }
            let t = self.ram.rv4(p + 0x50);
            let mut r3 = self.ram.rv4(p + 0x40);
            for k in 0..3 {
                r3[k] += t[k];
            }
            self.ram.wv4(p + 0x40, r3);
        }
        let t = g16f2c4(&self.m4(o + 0x30), &self.m4(o + 0x70));
        let t = g16f2c4(&t, &self.m4(p + 0x10));
        let model = self.ram.r32(self.ram.r32(o + 0x10) + 0x1c);
        let out = self.ram.r32(o + 0x1c);
        if self.ram.r32(model + 0x1c) == 0 {
            let r = g16f2c4(&self.m4(self.ram.r32(model + 8) + 0x10), &t);
            self.put_m4(out, &r);
        } else {
            let r = g16f2c4(&self.m4(self.ram.r32(model + 0x18) + 0x10), &t);
            self.put_m4(out, &r);
            let extra = self.ram.r32(o + 0x24);
            if extra != 0 {
                let r = g16f2c4(&self.m4(extra), &self.m4(out));
                self.put_m4(out, &r);
            }
        }
        self.ram.w32(p, self.ram.r32(p) | 4);
    }

    /// 0x1703a0: the object turned about Y by the angle a1 about its root: the root's position kept (the object's
    /// translation +0xa0 moved by how far the root moved); part 0's flag 4 cleared.
    pub(crate) fn f_1703a0(&mut self, a0: u32, a1: u32) {
        if self.ram.r32(self.ram.r32(a0 + 0x14)) & 4 == 0 {
            self.model_root_1701ac(a0, 0);
        }
        let before = self.ram.rv4(self.ram.r32(a0 + 0x1c) + 0x30);
        self.f_16e9c4(a0 + 0x70, a0 + 0x70, a1);
        self.model_root_1701ac(a0, 1);
        let after = self.ram.rv4(self.ram.r32(a0 + 0x1c) + 0x30);
        let dlt = sub4(before, after);
        let t = self.ram.rv4(a0 + 0xa0);
        self.ram.wv4(a0 + 0xa0, add4(t, dlt));
        let p = self.ram.r32(a0 + 0x14);
        self.ram.w32(p, self.ram.r32(p) & !4);
    }

    /// 0x170454: the object moved so its root is at the point a1; part 0's flag 4 cleared.
    pub(crate) fn f_170454(&mut self, a0: u32, a1: u32) {
        let sp = self.frame_push(0x10);
        self.f_170540(a0, sp);
        let dlt = sub4(self.ram.rv4(a1), self.ram.rv4(sp));
        self.ram.wv4(sp, dlt);
        let t = self.ram.rv4(a0 + 0xa0);
        self.ram.wv4(a0 + 0xa0, add4(t, dlt));
        let p = self.ram.r32(a0 + 0x14);
        self.ram.w32(p, self.ram.r32(p) & !4);
        self.frame_pop(0x10);
    }

    /// 0x1704c4: the object moved by the vector a1; part 0's flag 4 cleared.
    pub(crate) fn f_1704c4(&mut self, a0: u32, a1: u32) {
        let t = self.ram.rv4(a0 + 0xa0);
        let v = self.ram.rv4(a1);
        self.ram.wv4(a0 + 0xa0, add4(t, v));
        let p = self.ram.r32(a0 + 0x14);
        self.ram.w32(p, self.ram.r32(p) & !4);
    }

    /// 0x1704f4: the root's facing (the game's angle of its row 2's x / z, 0x120c5c), the root made first when
    /// stale.
    pub(crate) fn f_1704f4(&mut self, a0: u32) -> u32 {
        if self.ram.r32(self.ram.r32(a0 + 0x14)) & 4 == 0 {
            self.model_root_1701ac(a0, 0);
        }
        let m = self.ram.r32(a0 + 0x1c);
        self.f_120c5c(self.ram.rf32(m + 0x20), self.ram.rf32(m + 0x28))
    }

    /// 0x170540: the root's position into a1, the root made first when stale.
    pub(crate) fn f_170540(&mut self, a0: u32, a1: u32) {
        if self.ram.r32(self.ram.r32(a0 + 0x14)) & 4 == 0 {
            self.model_root_1701ac(a0, 0);
        }
        self.ram.copy(a1, self.ram.r32(a0 + 0x1c) + 0x30, 16);
    }

    // ---- the camera's moves, the motion players

    /// 0x171eb4: the camera's angles step of the record a3 (+0xa flags 0x200 / 0x400, +0x14 / +0x16 / +0x1a the
    /// angles' speeds) applied when not all zero: through 0x170dc0 (eye a1, target a2) or, flag 0x400, scaled by
    /// gp - 0x7d98 through 0x170fa0 (a2, a1), at 150; 1 when moved.
    pub(crate) fn f_171eb4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let sp = self.frame_push(0x10);
        let fl = self.ram.r16(a3 + 0xa);
        let (x, y, dz) = if fl & 0x200 == 0 {
            let k = self.ram.rf32(0x0020_c150);
            let x = (self.ram.ri16(a3 + 0x14) as i32).wrapping_neg() as f32 * k;
            let y = self.ram.ri16(a3 + 0x16) as i32 as f32 * k;
            (x, y, d(self.ram.r64(0x0020_30b0)))
        } else {
            let x = (self.ram.ri16(a3 + 0x14) as i32).wrapping_neg() as f32 * 91.0;
            let y = self.ram.ri16(a3 + 0x16) as i32 as f32 * self.ram.rf32(0x0020_c154);
            (x, y, 3.0)
        };
        let z = (self.ram.ri16(a3 + 0x1a) as f64 * dz) as f32;
        self.ram.wv4(sp, [x, y, z, 0.0]);
        let mut moved = 0;
        if x + y + z != 0.0 {
            if fl & 0x400 != 0 {
                let k = self.ram.rf32(0x0020_c158);
                let v = self.ram.rv4(sp).map(|c| c * k);
                self.ram.wv4(sp, v);
                self.f_170fa0(a0, a2, a1, sp, 150.0);
            } else {
                self.f_170dc0(a0, a1, a2, sp, 150.0);
            }
            moved = 1;
        }
        self.frame_pop(0x10);
        moved
    }

    /// 0x17208c: the camera record a0's eye (+0x20) and target (+0x30) moved by f12 of the way to a1 / a2.
    pub(crate) fn f_17208c(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let e = self.ram.rv4(a0 + 0x20);
        let dlt = sub4(self.ram.rv4(a1), e).map(|c| c * f12);
        let e = self.ram.rv4(a0 + 0x20);
        self.ram.wv4(a0 + 0x20, add4(e, dlt));
        let t = self.ram.rv4(a0 + 0x30);
        let dlt = sub4(self.ram.rv4(a2), t).map(|c| c * f12);
        let t = self.ram.rv4(a0 + 0x30);
        self.ram.wv4(a0 + 0x30, add4(t, dlt));
    }

    /// 0x172110: the camera moved (0x17208c) and its field of view eased by f12 from a3 to the one the distance
    /// between a1 and a2 asks for (the full 0x471c when far), the projection made (0x11e1b8): the new field of view.
    pub(crate) fn f_172110(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) -> u32 {
        self.f_17208c(a0, a1, a2, f12);
        let dv = sub4(self.ram.rv4(a1), self.ram.rv4(a2));
        let dist = ((dv[0] * dv[0] + dv[1] * dv[1]) + dv[2] * dv[2]).sqrt();
        self.ram.wf32(VU0_Q, dist);
        let x = dist as f64;
        let mut fov: i32 = 0x471c;
        if x <= d(self.ram.r64(0x0020_30b8)) {
            let mut t = ((x - d(self.ram.r64(0x0020_30c0))) / d(self.ram.r64(0x0020_30c8))) as f32;
            let lo = self.ram.rf32(0x0020_c15c);
            if t < lo {
                t = lo;
            }
            fov = (t * self.ram.rf32(0x0020_c160) + self.ram.rf32(0x0020_c164)) as i32;
        }
        let a = a3 as i32;
        let v = (a as f32 + fov.wrapping_sub(a) as f32 * f12) as i32;
        self.ram.wi32(0x001f_41bc, v);
        self.projection(v);
        self.ram.r32(0x001f_41bc)
    }

    /// 0x17290c: the a1-th record of the list a0 (a group, flag 0x100: its members from +0x18; a1 < 0 the first
    /// that is no group); a0 itself when no group, 0 when none.
    pub(crate) fn f_17290c(&mut self, a0: u32, a1: u32) -> u32 {
        if self.ram.r32(a0) & 0x100 == 0 {
            return a0;
        }
        let mut node = self.ram.r32(a0 + 0x18);
        let mut k = 1i32;
        loop {
            if self.ram.r32(node) == 1 {
                return 0;
            }
            if (a1 as i32) < 0 {
                let rec = self.ram.r32(node);
                if self.ram.r32(rec) & 0x100 == 0 {
                    return rec;
                }
            } else if k == a1 as i32 {
                return self.ram.r32(node);
            }
            node = self.ram.r32(node + 8);
            k += 1;
        }
    }

    /// 0x1775c8: a player's pending mirror (0x200) applied: the mirror flag 4 toggled; 1 when it was pending, else 0.
    pub(crate) fn f_1775c8(&mut self, a0: u32) -> u32 {
        let f = self.ram.r32(a0);
        if f & 0x200 != 0 {
            self.ram.w32(a0, (f & !0x200) ^ 4);
            return 1;
        }
        0
    }

    /// 0x177a34: a2 players copied from a1 to a0 (0x1776c4 each, a4 the program's t0: the slots below it take the
    /// source's channel values).
    pub(crate) fn f_177a34(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let mut regs = (a3, 0u32);
        let mut i = 0i32;
        while i < a2 as i32 {
            let o = (i as u32).wrapping_mul(0x44);
            regs = self.player_copy_1776c4(a0.wrapping_add(o), a1.wrapping_add(o), a4, regs);
            i += 1;
        }
    }

    /// 0x1776c4: player d made a copy of player s (flags, time, step, blend, start, motion): its slots' channels
    /// reset (the slots below `n` take s's channel values), then the motion's tracks bound as in s. `regs` the
    /// program's a3 / t5 (the last channel), which a track of neither key form keeps.
    fn player_copy_1776c4(&mut self, dp: u32, sp: u32, n: u32, regs: (u32, u32)) -> (u32, u32) {
        let (mut a3, mut t5) = regs;
        self.ram.w32(dp, self.ram.r32(sp));
        for o in [0x10u32, 0x1c, 0x14, 0x18] {
            self.ram.w32(dp + o, self.ram.r32(sp + o));
        }
        let m = self.ram.r32(sp + 0x20);
        self.ram.w32(dp + 0x20, m);
        self.ram.w32(dp + 0x24, self.ram.r32(sp + 0x24));
        if m == 0 {
            return (a3, t5);
        }
        let mut i = 0i32;
        while i < self.ram.ri32(dp + 0x30) {
            let ds = (i as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(dp + 8));
            let ss = (i as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(sp + 8));
            let f = self.ram.r32(dp);
            let skip = (f & 0x100 != 0 && self.ram.r32(ds) & 0xff_0000 & f == 0) || self.ram.r32(ds + 0xc) == 0;
            if !skip {
                let below = i < n as i32;
                for c in 0..3u32 {
                    a3 = ds + 0x10 + 0x30 * c;
                    t5 = ss + 0x10 + 0x30 * c;
                    if below {
                        self.ram.w32(a3, self.ram.r32(t5));
                        self.ram.copy(a3 + 0x10, t5 + 0x10, 16);
                    } else {
                        self.ram.w32(a3, self.ram.r32(a3) | 2);
                    }
                    self.ram.w32(a3, 0);
                    for o in [4u32, 8, 0xc, 0x20, 0x24] {
                        self.ram.w32(a3 + o, 0);
                    }
                }
            }
            i += 1;
        }
        let remap = self.ram.r32(dp + if self.ram.r32(dp) & 4 != 0 { 0x2c } else { 0x28 });
        let mut t2 = self.ram.r32(m + 4);
        let mut k = 0i32;
        while k < self.ram.ri16(self.ram.r32(dp + 0x20) + 2) as i32 {
            let mut slot = self.ram.ri16(t2 + 4) as i32;
            'track: {
                if slot < 0 {
                    break 'track;
                }
                let mut ds = (slot as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(dp + 8));
                let mut ss = (slot as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(sp + 8));
                if remap != 0 && slot < self.ram.ri16(remap) as i32 {
                    slot = self.ram.ri16(((slot as u32) << 1).wrapping_add(remap) + 2) as i32;
                    if slot < 0 {
                        break 'track;
                    }
                }
                if slot >= self.ram.ri32(dp + 0x30) {
                    break 'track;
                }
                if self.ram.r32(dp) & 0x400 != 0 {
                    ds = (slot as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(dp + 8));
                    ss = (slot as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(sp + 8));
                }
                let f = self.ram.r32(dp);
                if f & 0x100 != 0 && self.ram.r32(ds) & 0xff_0000 & f == 0 {
                    break 'track;
                }
                let pk = self.ram.ri16(((slot as u32) << 1).wrapping_add(self.ram.r32(dp + 0x34))) as i32;
                if pk < 0 {
                    break 'track;
                }
                let part = (pk as u32).wrapping_mul(0xb0).wrapping_add(self.ram.r32(dp + 0xc));
                self.ram.w32(ds + 0xc, part);
                let kind = self.ram.r32(t2);
                let form = if kind & 0x0200_0000 != 0 {
                    Some((0x0017_9298u32, 0x10u32))
                } else if kind & 0x0400_0000 != 0 {
                    Some((0x0017_9320, 0x50))
                } else {
                    None
                };
                if let Some((interp, size)) = form {
                    for (bit, off) in [(1u32, 0x10u32), (2, 0x40), (0x1c, 0x70)] {
                        if kind & bit != 0 {
                            a3 = ds + off;
                            t5 = ss + off;
                            self.ram.w32(a3 + 0x20, interp);
                            self.ram.w32(a3 + 0x24, size);
                        }
                    }
                }
                self.ram.w32(a3 + 0xc, t2);
                self.ram.w32(a3, self.ram.r32(t5));
                self.ram.w32(a3 + 4, self.ram.r32(t5 + 4));
                self.ram.w32(a3 + 8, self.ram.r32(t5 + 8));
                if kind & 1 != 0 {
                    self.ram.w32(a3 + 0x28, part + 0x50);
                }
                if kind & 2 != 0 {
                    self.ram.w32(a3 + 0x28, part + 0x60);
                }
                if kind & 0x1c != 0 {
                    self.ram.w32(a3 + 0x28, part + 0x70);
                }
                self.ram.copy(a3 + 0x10, t5 + 0x10, 16);
            }
            k += 1;
            t2 += 0x20;
        }
        (a3, t5)
    }

    /// 0x178868: a player's debug print (its flags, motion number and times; the frames of its first track's keys
    /// when that track has no slot): the prints are the debug menu's, whose text the engine drops.
    pub(crate) fn f_178868(&mut self, a0: u32) {
        let m = self.ram.r32(a0 + 0x20);
        if m == 0 {
            return;
        }
        self.f_10feb0(0x0020_3a10);
        self.f_10feb0(0x0020_3a38);
        let t = self.ram.r32(m + 4);
        if self.ram.ri16(t + 4) < 0 {
            let mut k = 0i32;
            while k < self.ram.ri16(t + 6) as i32 {
                self.f_10feb0(0x0020_d350);
                k += 1;
            }
            self.f_10feb0(0x0020_d358);
        }
    }

    /// 0x1798a0: a player's flags' names printed (the debug menu's text, dropped by the engine).
    pub(crate) fn f_1798a0(&mut self, a0: u32) {
        self.f_10feb0(0x0020_d460);
        let mut f = self.ram.r32(a0);
        for _ in 0..0x20 {
            if f & 1 != 0 {
                self.f_10feb0(0x0020_d468);
            }
            f >>= 1;
        }
        self.f_10feb0(0x0020_d358);
    }

    /// 0x179fc4: seconds f12 as a frame number (x 60, rounded half away from zero, - 1, at least 0).
    pub(crate) fn f_179fc4(&mut self, f12: f32) -> u32 {
        let t = f12 * 60.0;
        let r = if 0.0 < t { t + 0.5 } else { f12 * 60.0 - 0.5 };
        let v = (r as i32).wrapping_sub(1);
        v.max(0) as u32
    }

    /// 0x17a930: a row of sprites scrolled by a2 (a 16-bit fraction of the row's width): the texture a3 +0x2c made
    /// current (0x1f4e1c, its size into 0x1f4e00 / 0x1f4e04; the image's upload 0x10dfbc is the GS's), each of the
    /// a4 record's +0x28 tiles (width +0x30, height +0x34, the colour +0x14) drawn where it is on screen
    /// (0x1156c0), flipped by the a5 table's bits 1 / 2.
    pub(crate) fn f_17a930(&mut self, a0: u64, a1: u64, a2: u32, a3: u32, a4: u32, a5: u32) {
        let s2 = a4;
        let s4 = self.ram.r32(s2 + 0x30).wrapping_mul(self.ram.r32(s2 + 0x28)) as i32;
        let fp = (a1 >> 32) as i32;
        let s6 = self.ram.r32(s2 + 0x14);
        let mut s1 = a0 as u32 as i32 as i64 as u64;
        let s5 = (a0 >> 32) as i32;
        let mut s0 = (a2 as i16 as i32).wrapping_mul(s4);
        if s0 < 0 {
            s0 = s0.wrapping_add(0xffff);
        }
        s0 >>= 16;
        if s0 < 0 {
            s0 = s0.wrapping_add(s4);
        }
        self.f_11c2d8();
        let tex = self.ram.r32(a3 + 0x2c);
        self.ram.w32(0x001f_4e1c, tex);
        self.ram.w32(0x001f_4df8, 0);
        self.ram.w32(0x001f_4dfc, 0);
        self.ram.w32(0x001f_4e00, self.ram.r32(tex + 0x14));
        self.ram.w32(0x001f_4e04, self.ram.r32(tex + 0x18));
        s0 = s0.wrapping_neg();
        let s7 = (s5 as u32 as u64) << 32;
        let mut s3 = 0i32;
        while s3 < self.ram.ri32(s2 + 0x28) {
            s1 &= !0x60u64;
            let width = self.ram.ri16(0x001f_41b0) as i32;
            let w = self.ram.ri32(s2 + 0x30);
            let x = if s0 < width && s0.wrapping_add(w) >= 0 {
                Some(s0)
            } else {
                let v1 = s0.wrapping_add(s4);
                if v1 < width && v1.wrapping_add(w) >= 0 { Some(v1) } else { None }
            };
            if let Some(x) = x {
                let fl = self.ram.r16(((s3 as u32) << 2).wrapping_add(a5));
                if fl & 1 != 0 {
                    s1 |= 0x20;
                }
                if fl & 2 != 0 {
                    s1 |= 0x40;
                }
                let b0 = s7 | (s1 & 0xffff_ffff);
                let hy = (self.ram.ri16(0x001f_41ba) as i32).wrapping_add(fp) as u32 as u64;
                let lx = (self.ram.ri16(0x001f_41b8) as i32).wrapping_add(x) as u32 as u64;
                let b1 = (hy << 32) | lx;
                let b2 = ((self.ram.r32(s2 + 0x34) as u64) << 32) | self.ram.r32(self.ram.r32(0x001f_4e1c) + 0x14) as u64;
                self.f_1156c0(b0, b1, b2, s6);
            }
            s3 += 1;
            s0 = s0.wrapping_add(self.ram.ri32(s2 + 0x30));
        }
        self.f_11c2d8();
    }

    /// 0x17ac78: the point a2 through the matrix a1 by the VU0's vertex program (0xa1, `vu0_vertex`; the matrix
    /// stays in vf1..vf4 for 0x17acdc): its screen position (12.4 fixed point) and fog into a0, the clip flags
    /// returned.
    pub(crate) fn f_17ac78(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, f12: f32, f13: f32) -> u32 {
        let _ = (a3, a4, a5, a6, f12, f13);
        let m = self.m4(a1);
        self.vu0_set_matrix(&m);
        let v = self.ram.rv4(a2);
        let (out, flags) = self.vu0_vertex(&m, v);
        for (k, x) in out.iter().enumerate() {
            self.ram.wi32(a0 + 4 * k as u32, *x);
        }
        flags
    }

    /// 0x17acdc: the point a1 by the VU0's vertex program with the matrix the last 0x17ac78 left: into a0, the clip
    /// flags returned.
    pub(crate) fn f_17acdc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, f12: f32, f13: f32) -> u32 {
        let _ = (a2, a3, a4, a5, a6, f12, f13);
        let m = self.vu0_matrix();
        let v = self.ram.rv4(a1);
        let (out, flags) = self.vu0_vertex(&m, v);
        for (k, x) in out.iter().enumerate() {
            self.ram.wi32(a0 + 4 * k as u32, *x);
        }
        flags
    }

    // ---- the effects / extra bones

    /// 0x18a5ac: the word at a0 set to 8.
    pub(crate) fn f_18a5ac(&mut self, a0: u32, a1: u32, a2: u32, f12: f32, f13: f32, f14: f32) {
        let _ = (a1, a2, f12, f13, f14);
        self.ram.w32(a0, 8);
    }

    /// 0x18d59c: the object a0's extra bone a3's step (its record +0x18 + 0x70 a3, its part): a reset (0x2000:
    /// rotation +Y, scale 1 on 0x8000, the matrices' a1 origin (0x18a7d4), the length from +0x3c on 0x2000000);
    /// the dynamics (8: 0x184630); when the part is on (8) and the bone active (4): the slow return to the rest
    /// vector 0x1f6fb0 (0x1000, ending when near), else the reset of 0x802 and the chain's step (0x18d0f8 /
    /// 0x18b030).
    pub(crate) fn f_18d59c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let recs = self.ram.r32(a0 + 0x18);
        if recs == 0 {
            return;
        }
        let i = a3;
        let rec = i.wrapping_mul(0x70).wrapping_add(recs);
        let part = |m: &Self| i.wrapping_mul(0xb0).wrapping_add(m.ram.r32(a0 + 0x14));
        if self.ram.r32(rec + 4) & 0x2000 != 0 {
            let p = part(self);
            self.ram.wv4(p + 0x70, [0.0, 1.0, 0.0, 0.0]);
            if self.ram.r32(rec + 4) & 0x8000 != 0 {
                for o in [0x60u32, 0x64, 0x68] {
                    let p = part(self);
                    self.ram.wf32(p + o, 1.0);
                }
                let p = part(self);
                self.ram.w32(p + 0x6c, 0);
            }
            let p = part(self);
            self.ram.copy(p + 0x80, a1.wrapping_add(i << 6) + 0x30, 16);
            if self.ram.r32(rec + 4) & 0x0200_0000 != 0 {
                let v1 = self.ram.r32(rec + 0x3c);
                if v1 != 0 {
                    let p = part(self);
                    self.ram.w32(p + 0x54, self.ram.r32(v1 + 4));
                }
            }
            self.ram.w32(rec + 4, self.ram.r32(rec + 4) & !0x2000);
        }
        if self.ram.r32(rec + 4) & 8 != 0 {
            self.f_184630(a0, a1, a2, a3);
        }
        let p = part(self);
        if self.ram.r32(p) & 8 == 0 {
            return;
        }
        let f = self.ram.r32(rec + 4);
        if f & 4 == 0 {
            return;
        }
        if f & 0x1000 != 0 {
            let rest = self.ram.rv4(0x001f_6fb0);
            let cur = self.ram.rv4(p + 0x70);
            self.ram.wv4(0x001f_4090, sub4(rest, cur));
            let v = self.ram.rv4(0x001f_4090).map(|c| c * 0.25);
            self.ram.wv4(0x001f_4090, v);
            let q = part(self) + 0x70;
            let s = add4(self.ram.rv4(q), self.ram.rv4(0x001f_4090));
            self.ram.wv4(q, s);
            let p = part(self);
            let sum = (self.ram.rf32(p + 0x70) as f64).abs() + (self.ram.rf32(p + 0x78) as f64).abs();
            let sum = sum + (self.ram.rf32(p + 0x7c) as f64).abs();
            if sum < d(self.ram.r64(0x0020_5860)) {
                self.ram.w32(rec + 4, self.ram.r32(rec + 4) & !0x1000);
            }
            return;
        }
        let f = self.ram.r32(rec + 4);
        if f & 0x802 != 0 {
            if f & 2 != 0 {
                if self.ram.r32(rec) & 0x30_0000 != 0 {
                    let p = part(self);
                    self.ram.copy(rec + 0x50, p + 0x70, 16);
                }
                self.ram.wv4(rec + 0x40, [0.0; 4]);
            }
            let p = part(self);
            self.ram.copy(p + 0x80, a1.wrapping_add(i << 6) + 0x30, 16);
            self.ram.w32(rec + 4, self.ram.r32(rec + 4) & 0xffff_f61d);
        }
        if self.ram.r32(rec) & 0x1000 != 0 {
            self.f_18d0f8(a0, a1, a2, a3);
        } else {
            self.f_18b030(a0, a1, a2, a3);
        }
    }

    /// 0x18e5cc: every extra bone of object a0 that is on (1) and active (0x4004) marked for a reset (0x2000).
    pub(crate) fn f_18e5cc(&mut self, a0: u32) {
        let recs = self.ram.r32(a0 + 0x18);
        let n = self.ram.ri32(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c) + 0x1c);
        if recs == 0 {
            return;
        }
        let mut i = 0i32;
        while i < n {
            let r = (i as u32).wrapping_mul(0x70).wrapping_add(recs);
            let f = self.ram.r32(r + 4);
            if f & 1 != 0 && f & 0x4004 != 0 {
                self.ram.w32(r + 4, f | 0x2000);
            }
            i += 1;
        }
    }

    // ---- the sound library

    /// 0x1c0b78: a sound bank's file name into a0: by area a1 (0 "CMN_%03d", 1 / 3 a fighter's (by name below 15,
    /// "CHR_%03d" else), 2 the stage's ("STG_CMN" / "STG_%03d")) of number a2, then "_%02d" of a3 and three digits
    /// of (a3 % 10) x 100 + a4 (the program's t0), then the suffix a5 (t1) appended.
    pub(crate) fn f_1c0b78(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) {
        let (area, n) = (a1 as i32, a2 as i32);
        let chr = |m: &mut Self| {
            if n < 0xf {
                let name = m.ram.r32(0x001f_8de0u32.wrapping_add((n as u32) << 2));
                m.f_1ebd30(a0, 0x0020_dba8, [name, 0, 0, 0, 0, 0]);
            } else {
                m.f_1ebd30(a0, 0x0020_7ec8, [a2, 0, 0, 0, 0, 0]);
            }
        };
        match area {
            1 | 3 => chr(self),
            0 => {
                self.f_1ebd30(a0, 0x0020_7eb8, [a2, 0, 0, 0, 0, 0]);
            }
            2 => {
                if n == 0 {
                    self.f_1ebd30(a0, 0x0020_dbb0, [a2, 0, 0, 0, 0, 0]);
                } else {
                    self.f_1ebd30(a0, 0x0020_7ed8, [a2, 0, 0, 0, 0, 0]);
                }
            }
            _ => {}
        }
        self.f_1ebd30(a0 + 7, 0x0020_dbb8, [a3, 0, 0, 0, 0, 0]);
        let v = ((a3 as i32 % 10).wrapping_mul(100).wrapping_add(a4 as i32)) % 1000;
        self.f_1ebd30(a0 + 9, 0x0020_dbc0, [v as u32, 0, 0, 0, 0, 0]);
        self.strcat_native(a0, a5);
    }

    /// 0x1c4078: the sound bank of id a0 for slot a1 (0..4, by 0x1f430e's language for slots 1..4): its name's
    /// address (0 when the slot does not have it), its second name into 0x2113c8 (a3 when none), the slot's id
    /// (0x2113e0) recorded; 1 when the slot has it already. The program's a3 was missing from the generated
    /// signature (a2 is not read).
    pub(crate) fn f_1c4078(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let _ = a2;
        let slot = 0x0021_13e0u32.wrapping_add(a1 << 2);
        if self.ram.r32(slot) == a0 {
            return 1;
        }
        self.ram.w32(slot, a0);
        let alt = self.ram.r8(0x001f_430e) != 0;
        let id = a0 as i32;
        let found: Option<(u32, u32)> = match a1 {
            0 => (id == 0).then_some((0x001f_8e70, 0x0020_8770)),
            1 => (id == 0).then_some((0x001f_8e78, if alt { 0x0020_8790 } else { 0x0020_8780 })),
            4 => match id {
                1 => Some((0x001f_8ea0, 0x0020_87a0)),
                2 => Some((0x001f_8ea8, 0x0020_87b0)),
                3 => Some((0x001f_8eb0, 0x0020_87c0)),
                4 => Some((0x001f_8eb8, 0x0020_87d0)),
                5 => Some((0x001f_8ec0, 0x0020_87e0)),
                6 => Some((0x001f_8ec8, 0x0020_87f0)),
                7 => Some((0x001f_8ed0, 0x0020_8800)),
                8 => Some((0x001f_8ed8, 0x0020_8810)),
                9 => Some((0x001f_8ee0, 0x0020_8820)),
                0x100 => Some((0x001f_8e80, if alt { 0x0020_dcd8 } else { 0x0020_8830 })),
                _ => None,
            },
            2 | 3 => {
                let t: Option<(u32, u32, u32)> = match id {
                    1 => Some((0x001f_8f08, 0x0020_8840, 0x0020_8920)),
                    2 => Some((0x001f_8f30, 0x0020_8850, 0x0020_8930)),
                    3 => Some((0x001f_8f28, 0x0020_8860, 0x0020_8940)),
                    4 => Some((0x001f_8f48, 0x0020_8870, 0x0020_8950)),
                    5 => Some((0x001f_8f38, 0x0020_8880, 0x0020_8960)),
                    6 => Some((0x001f_8f10, 0x0020_8890, 0x0020_8970)),
                    7 => Some((0x001f_8f20, 0x0020_88a0, 0x0020_8980)),
                    8 => Some((0x001f_8f50, 0x0020_88b0, 0x0020_88b0)),
                    9 => Some((0x001f_8f58, 0x0020_88d0, 0x0020_89a0)),
                    0xa => Some((0x001f_8f40, 0x0020_88e0, 0x0020_89b0)),
                    0xb => Some((0x001f_8f18, 0x0020_88f0, 0x0020_89c0)),
                    0xc => Some((0x001f_8f00, 0x0020_88c0, 0x0020_8990)),
                    0xd => Some((0x001f_8f60, 0x0020_8900, 0x0020_8900)),
                    0xe => Some((0x001f_8f68, 0x0020_8910, 0x0020_8910)),
                    0x100 => Some((0x001f_8e88, 0x0020_dce0, 0x0020_dce0)),
                    0x101 => Some((0x001f_8e90, 0x0020_dce8, 0x0020_dce8)),
                    _ => None,
                };
                t.map(|(second, plain, other)| (second, if alt { other } else { plain }))
            }
            _ => None,
        };
        let (second, name) = found.unwrap_or((a3, 0));
        self.ram.w32(0x0021_13c8u32.wrapping_add(a1 << 2), second);
        name
    }

    /// 0x1c49d4: a voice pair of kind a0 for the event a1 (3: the last one, gp - 0x6224): kind 0 plays the pair
    /// (when voices are on, gp - 0x5ef0 0x10 and not 0x20; the event recorded), kind 3 stops it; 1 done, -1 when
    /// the event has no pair (10 / 0xb 0x200 / 0x201, 0x11 0x136 / 0x138, 0x12 7 / 0xc, 0x13 8 / 0xd, 0x14 0x137 /
    /// 0x139).
    pub(crate) fn f_1c49d4(&mut self, a0: u32, a1: u32) {
        let _ = self.voice_pair_1c49d4(a0, a1);
    }

    fn voice_pair_1c49d4(&mut self, a0: u32, a1: u32) -> u32 {
        let a1 = if a0 == 3 { self.ram.r32(0x0020_dccc) } else { a1 };
        let (a3, s0): (i32, i32) = match a1 {
            10 | 0xb => (0x200, 0x201),
            0x11 => (0x136, 0x138),
            0x12 => (7, 0xc),
            0x13 => (8, 0xd),
            0x14 => (0x137, 0x139),
            _ => (-1, -1),
        };
        if a3 < 0 {
            return u32::MAX;
        }
        let hi = |x: i32| (if x > -1 { x } else { x + 0xff }) >> 8;
        match a0 {
            0 => {
                let f = self.ram.r32(0x0020_e000);
                if f & 0x20 != 0 {
                    return 1;
                }
                if f & 0x10 == 0 {
                    return 1;
                }
                self.ram.w32(0x0020_dccc, a1);
                self.sound_pair_1c8d7c(hi(a3) as u32, (a3 & 0xff) as u32, hi(s0) as u32, (s0 & 0xff) as u32);
                1
            }
            3 => {
                self.ram.wi32(0x0020_dccc, -1);
                self.sound_stop_1c8df0(hi(a3) as u32, (a3 & 0xff) as u32);
                self.sound_stop_1c8df0(hi(s0) as u32, (s0 & 0xff) as u32);
                1
            }
            _ => 1,
        }
    }

    /// 0x1c8d7c: two sounds (bank, number) played (RPC 0x310 with the list on the stack).
    fn sound_pair_1c8d7c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let sp = self.frame_push(0x10);
        self.ram.w32(sp, (a0 << 16) | a1);
        self.ram.w32(sp + 4, (a2 << 16) | a3);
        self.f_1c9040(0, 0, 0x310, 2, sp as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        self.frame_pop(0x10);
    }

    /// 0x1c8df0: a sound (bank a0, number a1) stopped: its voice asked for (RPC 0x303), stopped when it has one
    /// (0x301).
    fn sound_stop_1c8df0(&mut self, a0: u32, a1: u32) -> u32 {
        let v = self.f_1c9040(0, 0, 0x303, a1 as u64, a0 as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        if v == 0 {
            return 0;
        }
        self.f_1c9040(0, 0, 0x301, v as u64, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    }

    /// 0x1c5218: the sound request queue emptied (its count gp - 0x6228, its 64 entries' first half-words).
    pub(crate) fn f_1c5218(&mut self) {
        self.ram.w32(0x0020_dcc8, 0);
        for i in 0..0x40u32 {
            self.ram.w16(0x0021_0fc8 + 16 * i, 0);
        }
    }

    /// 0x1c8938: the sound banks a0 (header) and a1 (body) loaded and sent to the IOP (RPC 0x100 with their buffers,
    /// a2 the program's), waiting for its status (0x102), its version printed (0x107). The files' size and loading
    /// (0x11a4dc / 0x119bf0) and the IOP thread (0x1c9720) as `w_deep` has them.
    pub(crate) fn f_1c8938(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let sp = self.frame_push(0x160);
        self.ram.w32(sp + 0xb0, 0);
        self.f_1c9720(sp + 0xb0, 5);
        let s3 = self.f_123544(POOL, 0x19000);
        let s2 = self.f_123544(POOL, 0xfa000);
        'outer: loop {
            self.ram.w32(sp, 0x1888);
            self.ram.w32(sp + 0x18, s3);
            self.ram.w32(sp + 0x1c, 0x19000);
            let n = self.f_11a4dc(a0);
            self.ram.w32(sp + 0x20, n);
            self.ram.w32(sp + 0x60, s2);
            self.ram.w32(sp + 0x64, 0xfa000);
            let n = self.f_11a4dc(a1);
            self.ram.w32(sp + 0x68, n);
            self.f_119bf0(a0, s3);
            self.f_119bf0(a1, s2);
            self.ram.w16(sp + 0x10, 1);
            self.ram.w32(sp + 8, a2);
            self.ram.w32(sp + 0xc, 0);
            self.f_1c9040(0, 0, 0x100, sp as u64, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            loop {
                let v = self.f_1c9040(0, 0, 0x102, 0, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                if v == 0 {
                    break 'outer;
                }
                if v != u32::MAX {
                    self.f_1ebbd8(0x0020_98f8);
                    continue 'outer;
                }
            }
        }
        let _ = self.f_1c9040(0, 0, 0x107, 0, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        self.f_1ebbd8(0x0020_9918);
        self.f_123424(POOL, s3);
        self.f_123424(POOL, s2);
        self.frame_pop(0x160);
        0
    }

    /// 0x1c8b8c: the sound banks a1 / a2 loaded for the IOP's slot a0 (RPC 0x10a until accepted, then the status
    /// 0x102 until ready), the files' size and loading by 0x11a4dc / 0x119bf0.
    pub(crate) fn f_1c8b8c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let sp = self.frame_push(0x110);
        let s2 = self.f_123544(POOL, 0x19000);
        let s1 = self.f_123544(POOL, 0xfa000);
        loop {
            loop {
                self.ram.w32(sp, 0x1888);
                self.ram.w32(sp + 4, s2);
                self.ram.w32(sp + 8, 0x19000);
                let n = self.f_11a4dc(a1);
                self.ram.w32(sp + 0xc, n);
                self.ram.w32(sp + 0x4c, s1);
                self.ram.w32(sp + 0x50, 0xfa000);
                let n = self.f_11a4dc(a2);
                self.ram.w32(sp + 0x54, n);
                self.f_119bf0(a1, s2);
                self.f_119bf0(a2, s1);
                let v = self.f_1c9040(0, 0, 0x10a, a0 as u64, sp as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                if v == 0 {
                    break;
                }
            }
            let v = loop {
                let v = self.f_1c9040(0, 0, 0x102, 0, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                if v == 0 {
                    break v;
                }
            };
            if v == 0 {
                break;
            }
        }
        self.f_123424(POOL, s2);
        self.f_123424(POOL, s1);
        self.frame_pop(0x110);
        0
    }

    /// 0x1c8ed4: the IOP's sound command 0x401 (0, 0): both streams stopped at once.
    pub(crate) fn f_1c8ed4(&mut self) {
        self.f_1c9040(0, 0, 0x401, 0, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// 0x1c8f00: the IOP's sound command 0x406 (0, 1, 0): the streams paused.
    pub(crate) fn f_1c8f00(&mut self) {
        self.f_1c9040(0, 0, 0x406, 0, 1, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// 0x1c8f30: the IOP's sound command 0x406 (0, 2, 0): the streams resumed.
    pub(crate) fn f_1c8f30(&mut self) {
        self.f_1c9040(0, 0, 0x406, 0, 2, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// 0x1c8f60: the IOP's sound command 0x401 (0, a0): both streams faded out over a0 ticks, then stopped.
    pub(crate) fn f_1c8f60(&mut self, a0: u32) {
        self.f_1c9040(0, 0, 0x401, 0, a0 as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// 0x1c9040: the sound RPC (command a2, its arguments a3, t0.., `mode` a0 != 0, the end function a1): the
    /// arguments marshalled into the buffer 0x212840 as the command wants, the call (0x1d4c50), the reply's part
    /// copied to the caller's buffer for the commands that return one; [0x212844] returned.
    pub(crate) fn f_1c9040(
        &mut self,
        a0: u32,
        a1: u32,
        a2: u32,
        a3: u64,
        a4: u64,
        a5: u64,
        a6: u64,
        a7: u64,
        f12: f32,
        f13: f32,
        f14: f32,
        f15: f32,
        f16: f32,
        f17: f32,
        f18: f32,
    ) -> u32 {
        let _ = (f12, f13, f14, f15, f16, f17, f18);
        let args = [a3 as u32, a4 as u32, a5 as u32, a6 as u32, a7 as u32];
        let b = RPC_BUF;
        let cmd = a2 as i32;
        let mut s4 = 0u32;
        let (mut recv, mut send): (u32, u32);
        match cmd {
            0x100 => {
                s4 = args[0];
                self.ram.copy(b, s4, 0xb0);
                self.ram.w32(b + 0xa8, self.ram.r32(0x0021_2a68));
                send = 0xb0;
                recv = 4;
            }
            0x104 | 0x200 => {
                self.ram.w32(b, args[0]);
                s4 = args[1];
                if s4 == 0 {
                    self.ram.w32(b + 4, 0);
                    send = 8;
                } else {
                    self.ram.copy(b + 4, s4, if cmd == 0x104 { 4 } else { 8 });
                    send = if cmd == 0x104 { 8 } else { 0xc };
                }
                recv = 4;
            }
            0x10b => {
                self.ram.w32(b, args[0]);
                self.ram.w32(b + 4, args[1]);
                send = 8;
                recv = 0;
            }
            0x10a | 0x400 | 0x500 | 0x503 => {
                self.ram.w32(b, args[0]);
                s4 = args[1];
                let n = match cmd {
                    0x10a => 0x94,
                    0x400 => 0x60,
                    0x500 => 0x58,
                    _ => 0x10,
                };
                self.ram.copy(b + 4, s4, n);
                send = n + 4;
                recv = 4;
            }
            0x108 => {
                s4 = args[0];
                send = 0;
                recv = 0x44;
            }
            0x300 => {
                self.ram.w32(b, args[0]);
                s4 = args[1];
                if s4 != 0 {
                    self.ram.copy(b + 4, s4, 0xc);
                    send = 0x10;
                } else {
                    self.ram.w32(b + 4, 0);
                    send = 8;
                }
                recv = 4;
            }
            0x311 | 0x403 => {
                self.ram.w32(b, args[0]);
                s4 = args[1];
                self.ram.copy(b + 4, s4, 0xc);
                send = 0x10;
                recv = 4;
            }
            0x310 => {
                self.ram.w32(b, args[0]);
                self.ram.copy(b + 4, args[1], args[0] << 2);
                s4 = args[2];
                recv = (self.ram.r32(b).wrapping_add(1)) << 2;
                send = recv;
            }
            0x313 => {
                s4 = args[0];
                self.ram.copy(b, s4, 0x10);
                send = 0x14;
                recv = 0;
            }
            0x314 => {
                self.ram.w32(b, args[0]);
                self.ram.w32(b + 4, args[1]);
                s4 = args[2];
                send = 8;
                recv = 0x1c;
            }
            0x312 | 0x404 | 0x504 => {
                self.ram.w32(b, args[0]);
                s4 = args[1];
                send = 0;
                recv = if cmd == 0x504 { 0x14 } else { 0x10 };
            }
            _ => {
                for (k, a) in args.iter().take(4).enumerate() {
                    self.ram.w32(b + 4 * k as u32, *a);
                }
                send = 0x10;
                recv = 0x10;
            }
        }
        if send & 0xf != 0 {
            send = (send & !0xf) + 0x10;
        }
        if recv & 0xf != 0 {
            recv = (recv & !0xf) + 0x10;
        }
        // what the IOP's sound driver receives, for the engine's audio (`sound`)
        self.sound_rpc(a2, b);
        self.f_1d4c50(RPC_CLIENT, a2, (a0 != 0) as u32, b, send, b, recv, a1);
        match cmd {
            0x312 | 0x404 => {
                self.ram.copy(s4, b + 4, 12);
            }
            0x108 => {
                self.ram.copy(s4, b + 4, 0x40);
            }
            0x310 => {
                if s4 != 0 {
                    self.ram.copy(s4, b + 4, recv.wrapping_sub(4));
                }
            }
            0x314 => {
                self.ram.copy(s4, b + 4, 0x18);
            }
            0x504 => {
                self.ram.copy(s4, b + 4, 0x10);
            }
            _ => {}
        }
        self.ram.r32(b + 4)
    }

    /// 0x1d4c50: sceSifCallRpc (client a0, function a1, mode a2, send a3 / a4 bytes, receive a5 / a6 bytes, end
    /// function a7): there is no IOP in the engine, so no packet is sent; the reply is all zero (success, nothing
    /// pending) and the call returns 0.
    pub(crate) fn f_1d4c50(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) -> u32 {
        let _ = (a0, a1, a2, a3, a4, a7);
        if a5 != 0 && a6 != 0 {
            self.ram.fill(a5, 0, a6 as usize);
        }
        0
    }

    /// 0x1d5318: a free entry of the IOP request table (0x215950, 16 of 0x10: +4 0) taken (+4 0x10000000): its
    /// address, 0 when none (with the interrupts off in the program).
    pub(crate) fn f_1d5318(&mut self) -> u32 {
        let mut p = 0x0021_5950u32;
        while p < 0x0021_5a50 {
            if self.ram.r32(p + 4) == 0 {
                self.ram.w32(p + 4, 0x1000_0000);
                return p;
            }
            p += 0x10;
        }
        0
    }

    /// 0x1d53c0: 0.
    pub(crate) fn f_1d53c0(&mut self) -> u32 {
        0
    }

    /// 0x1d53c8: nothing (an empty function).
    pub(crate) fn f_1d53c8(&mut self) {}

    /// 0x1d53d8: the IOP heap's RPC bound (the bind's wait for the IOP's server is the IOP's: no IOP, bound at once),
    /// the request table cleared, the first call (0xff), the IOP's answer (0x215880) into 0x215a78, 0x1f9314 1; 0,
    /// or 0xfffeffff when the call fails.
    pub(crate) fn f_1d53d8(&mut self) -> u32 {
        let mut p = 0x0021_5950u32;
        while p < 0x0021_5a50 {
            self.ram.w32(p + 4, 0);
            p += 0x10;
        }
        let r = self.f_1d4c50(0x0021_5a50, 0xff, 0, 0, 0, 0, 0, 0);
        if (r as i32) < 0 {
            return 0xfffe_ffff;
        }
        self.ram.w32(0x0021_5a78, self.ram.r32(0x0021_5880));
        self.ram.w32(0x001f_9314, 1);
        0
    }

    /// 0x1d5520: 1 when the IOP's answer (0x215a78) is neither of the two library versions' tags (0x1f92f8,
    /// *0x1f931c).
    pub(crate) fn f_1d5520(&mut self) -> u32 {
        if self.memcmp_native(0x0021_5a78, 0x001f_92f8, 4) == 0 {
            return 0;
        }
        let other = self.ram.r32(0x001f_931c);
        (self.memcmp_native(0x0021_5a78, other, 4) != 0) as u32
    }

    // ---- the VU0 math library

    /// 0x1d7370: sceVu0MulMatrix: a0 = a2's rows through a1 (a2 x a1).
    pub(crate) fn f_1d7370(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let _ = f12;
        let m = self.m4(a1);
        for i in 0..4 {
            let v = self.ram.rv4(a2 + 16 * i);
            self.ram.wv4(a0 + 16 * i, vxm(v, &m));
        }
    }

    /// 0x1d7400: sceVu0Normalize: a0 = a1's xyz x 1 / its length, w 0 (Q left at 1 / length).
    pub(crate) fn f_1d7400(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let _ = (a2, f12);
        let v = self.ram.rv4(a1);
        let len = ((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2]).sqrt();
        let q = super::ps2_div(1.0, len);
        self.ram.wf32(VU0_Q, q);
        self.ram.wv4(a0, [v[0] * q, v[1] * q, v[2] * q, 0.0]);
    }

    /// 0x1d7438: sceVu0TransposeMatrix: a0 = a1 transposed (the words moved).
    pub(crate) fn f_1d7438(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let _ = (a2, f12);
        let w: [[u32; 4]; 4] = std::array::from_fn(|r| std::array::from_fn(|c| self.ram.r32(a1 + 16 * r as u32 + 4 * c as u32)));
        for (r, row) in w.iter().enumerate() {
            for (c, _) in row.iter().enumerate() {
                self.ram.w32(a0 + 16 * r as u32 + 4 * c as u32, w[c][r]);
            }
        }
    }

    /// 0x1d75a0: sceVu0ScaleVector: a0 = a1 x f12.
    pub(crate) fn f_1d75a0(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let _ = a2;
        let v = self.ram.rv4(a1).map(|c| c * f12);
        self.ram.wv4(a0, v);
    }

    /// 0x1d75e8: sceVu0CopyVector: 16 bytes from a1 to a0.
    pub(crate) fn f_1d75e8(&mut self, a0: u32, a1: u32, f12: f32) {
        let _ = f12;
        self.ram.copy(a0, a1, 16);
    }

    /// 0x1d7660: sceVu0UnitMatrix: a0 = the identity.
    pub(crate) fn f_1d7660(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
        let _ = (a1, a2, a3, f12);
        self.put_m4(a0, &IDENTITY);
    }

    // ---- the C library

    /// 0x1e73c8: __divdi3, the signed 64-bit quotient a0 / a1 (64-bit arguments in the program: here their low
    /// words sign-extended; a division by zero gives 0).
    pub(crate) fn f_1e73c8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let _ = (a2, a3);
        let (x, y) = (a0 as i32 as i64, a1 as i32 as i64);
        if y == 0 {
            return 0;
        }
        x.wrapping_div(y) as u32
    }

    /// 0x1e7dc8: __floatdisf, a 64-bit integer to float (its callers pass zero-extended 32-bit values).
    pub(crate) fn f_1e7dc8(&mut self, a0: u32) -> f32 {
        a0 as f32
    }

    /// 0x1e8510: __muldi3, the 64-bit product a0 x a1 (its low word).
    pub(crate) fn f_1e8510(&mut self, a0: u32, a1: u32) -> u32 {
        (a0 as i32 as i64).wrapping_mul(a1 as i32 as i64) as u32
    }

    /// 0x1e9cf0: __make_dp (the soft-float library's double from class a0, sign a1, exponent a2, fraction a3): its
    /// result is v0's 64 bits, which the signature does not return; it has no other effect (only the native
    /// __extendsfdf2 called it).
    pub(crate) fn f_1e9cf0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let _ = (a0, a1, a2, a3);
    }

    /// 0x1e9e88: __unpack_f: the float at a0 into the fp_number at a1 (+0 class: 2 zero, 3 normal, 4 infinity, 0 / 1
    /// signalling / quiet NaN; +4 sign, +8 exponent, +0xc fraction).
    pub(crate) fn f_1e9e88(&mut self, a0: u32, a1: u32) {
        let v = self.ram.r32(a0);
        let frac = v & 0x7f_ffff;
        let exp = (v >> 23) & 0xff;
        self.ram.w32(a1 + 4, v >> 31);
        if exp == 0 {
            self.ram.w32(a1, 2);
            return;
        }
        if exp == 0xff {
            if frac == 0 {
                self.ram.w32(a1, 4);
                return;
            }
            self.ram.w32(a1, if frac & 0x10_0000 != 0 { 1 } else { 0 });
            self.ram.w32(a1 + 0xc, frac);
            return;
        }
        self.ram.w32(a1 + 0xc, (frac << 7) | 0x4000_0000);
        self.ram.w32(a1 + 8, exp.wrapping_sub(0x7f));
        self.ram.w32(a1, 3);
    }

    /// 0x1ec3c4: strcpy (a1 to a0).
    pub(crate) fn f_1ec3c4(&mut self, a0: u32, a1: u32) {
        self.strcpy_native(a0, a1);
    }
}

/// x r0 + y r1 + z r2 of a 3-row product (VMULAx / VMADDAy / VMADDz).
fn vxm3(m: &M4, v: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|c| (v[0] * m[0][c] + v[1] * m[1][c]) + v[2] * m[2][c])
}
