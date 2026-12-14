//! The PS2 game's code at 0x100000..0x125000, ported (engine addition): see `prog` for the conventions.
//!
//! The program's 2D graphics library: its functions build GIF packets (A+D register writes and REGLIST primitives)
//! for the DMA to send to the GS. The engine has no GS, so each function is ported as its effect on the GS: a
//! register write sets the machine's mirror of the GS's registers (`Machine::gs_regs`, plus `gs_alpha` / `gs_test`
//! for ALPHA_n / TEST_n), a primitive becomes entries of the engine's draw list (`Machine::draws`). The context
//! (registers _1 or _2) is the program's: context 1 when the flags word 0x1f4320 has bit 3 (its "direct" packet),
//! else context 2. The packet bookkeeping (the buffer pointers at 0x1f4328 / 0x1f4444, the GIF tags' counts, the
//! "Gif Size Over" check and its printf, the DMA kicks 0x1d2460 / 0x105f58 / 0x11ca8c, the DMA wait 0x11ca3c) has
//! no effect for the engine and is left out everywhere.
//!
//! Registers set:
//! - 0x111738: none (the PRIM bits word 0x1f4e10 in the RAM: bits 5..7 = AA1, FGE, ABE... as the program sets them)
//! - 0x11176c: ALPHA_n (by blend form), PABE, FBA_n = 0; 0x111af0: the same with the fixed alpha (FIX)
//! - 0x111e68: TEST_n; 0x1121b4: TEXFLUSH; 0x112714: COLCLAMP; 0x1129bc: FBA_n; 0x112c74: TEXA; 0x112f24: ZBUF_n
//!   (the Z write mask); 0x11320c: TEX1_n (the filters); 0x1137d4: FOGCOL
//! - every primitive also leaves PRIM, RGBAQ, UV, XYZF2 (and TEX0_n for textured ones) as its last write set them.
//!
//! Primitives drawn (`Draw2d`, corners top left, top right, bottom left, bottom right):
//! - 0x1143f8 a point (a one-pixel quad); 0x114754 a line, 0x114ae8 a Gouraud line, 0x117290 / 0x117ac4 the same
//!   between two projected 3D points (a line is a quad one pixel thick; a Gouraud line is split into segments of
//!   their colour, the draw list having one colour a quad)
//! - 0x114eb8 a filled rectangle, 0x115280 a Gouraud rectangle (split into cells of the GS's interpolated colour)
//! - 0x1156c0 a textured rectangle, 0x11630c a turned textured rectangle, 0x118688 a turned textured rectangle at
//!   a projected 3D point (the texture: the program's texture entry at 0x1f4e1c, its rectangle at 0x1f4df8)
//! - composed of those: 0x116fa0 a circle (16 lines), 0x11900c a matrix's axes, 0x119148 a 3D cross, 0x119278 a
//!   box, 0x119510 a circle around a 3D point, 0x11978c a grid
//! - 0x116c0c sends a triangle strip of two vertices: no triangle (nothing drawn)
//! - 0x107804 / 0x10792c upload data to VU1 (no GS register, nothing for the engine)
//!
//! Locals the program keeps on its stack and passes to other functions by address are kept at `LOCALS` (in the
//! RAM's top, where the program's stack is).
//!
//! State: none (the game's memory)

use super::super::Machine;
use super::super::draw::{Draw2d, TexRef};

/// The library's flags: bit 0 the immediate packet's mode (0x11cc80), bit 1 the double buffer, bit 3 the direct
/// packet (context 1).
const LIB_FLAGS: u32 = 0x001f_4320;
/// The Z buffer's base (ZBUF's FBP in words, 0x112f24).
const ZBUF_BASE: u32 = 0x001f_4260;
/// The screen's size (i16 width, height), the field's y offset (i16), the frame mode byte (no field halving).
const SCREEN_SIZE: u32 = 0x001f_41b0;
const FIELD_Y: u32 = 0x001f_41b6;
const FRAME_MODE: u32 = 0x001f_420f;
/// The projection's screen distance, the turned sprites' y scale (the field's aspect).
const SCREEN_DISTANCE: u32 = 0x001f_4450;
const TURN_Y_SCALE: u32 = 0x001f_4458;
/// The camera's view x projection.
const VIEW_PROJECTION: u32 = 0x001f_4590;
/// The fog's two factors (0x113b98, 0x113cdc), the fog's reference point (0x113b98).
const FOG_SCALE: u32 = 0x001f_476c;
const FOG_OFFSET: u32 = 0x001f_477c;
const FOG_ORIGIN: u32 = 0x001f_4520;
/// The 2D origin (x, y ints), the billboard's size (floats, 0x118688).
const ORIGIN: u32 = 0x001f_4d80;
const BILLBOARD_SIZE: u32 = 0x001f_4d88;
/// The RGBAQ's Q (ORed into every colour).
const RGBAQ_Q: u32 = 0x001f_4dd0;
/// The texture rectangle (u, v, w, h ints in texels), the CLUT's entry (CSA), the turn angle (float, the game's
/// 0x10000 a turn), the texture entry, the PRIM bits, the Gouraud colours' pointer (4 RGBA words).
const TEX_RECT: u32 = 0x001f_4df8;
const CLUT_ENTRY: u32 = 0x001f_4e08;
const PRIM_BITS: u32 = 0x001f_4e10;
const TURN_ANGLE: u32 = 0x001f_4e18;
const TEX_ENTRY: u32 = 0x001f_4e1c;
const GOURAUD_COLOURS: u32 = 0x001f_4e20;
/// The colour state (0x11e4c4): r, g, b, a (i16), q (float); its RGBAQ copies in two packet templates.
const COLOUR_STATE: u32 = 0x001f_4310;
const COLOUR_RGBAQ: [u32; 2] = [0x001f_49c0, 0x001f_4b30];
/// The sine table's pointer (0x4000 floats a turn; the cosine 0x1000 on), the degrees' factors to the game's angle.
const SINE_TABLE: u32 = 0x0020_c4d4;
const ANGLE_PER_DEGREE: u32 = 0x0020_bf08;
const ANGLE_PER_DEGREE_2: u32 = 0x0020_bf0c;
/// The program's stack frames' stand-in (locals passed by address): projections 0x00.., 0x119148's points 0x100,
/// 0x11900c's 0x140, 0x119278's box 0x200, 0x11978c's grid 0x300.
const LOCALS: u32 = 0x01ff_c000;

/// GS registers.
const PRIM: usize = 0x00;
const RGBAQ: usize = 0x01;
const UV: usize = 0x03;
const XYZF2: usize = 0x04;
const TEX0_1: usize = 0x06;
const TEX1_1: usize = 0x14;
const TEXA: usize = 0x3b;
const FOGCOL: usize = 0x3d;
const TEXFLUSH: usize = 0x3f;
const ALPHA_1: usize = 0x42;
const ALPHA_2: usize = 0x43;
const COLCLAMP: usize = 0x46;
const TEST_1: usize = 0x47;
const TEST_2: usize = 0x48;
const PABE: usize = 0x49;
const FBA_1: usize = 0x4a;
const ZBUF_1: usize = 0x4e;

/// A 32-bit register value as the EE holds it (sign-extended to 64 bits).
fn sx(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// The upper word of a 64-bit argument (signed: dsra32).
fn hi(v: u64) -> i32 {
    (v >> 32) as i32
}

/// The x / y of an XYZF2 value in pixels, its Z.
fn xy_of(v: u64) -> [f32; 2] {
    [(v & 0xffff) as f32 / 16.0, ((v >> 16) & 0xffff) as f32 / 16.0]
}

fn z_of(v: u64) -> u32 {
    ((v >> 32) & 0xff_ffff) as u32
}

/// The u / v of a UV value in texels.
fn uv_of(v: u64) -> [f32; 2] {
    [(v & 0x3fff) as f32 / 16.0, ((v >> 16) & 0x3fff) as f32 / 16.0]
}

/// An XYZF2 value as the program builds it: x, y in 1/16 pixel, the upper word (Z, fog) as given.
pub(super) fn xyzf(x16: i32, y16: i32, upper: u64) -> u64 {
    (x16 as i64 as u64) | (((y16 as i64) << 16) as u64) | upper
}

/// An XYZF2 value from a projected vertex (x, y in 1/16 pixel, Z and fog in 1/16).
pub(super) fn xyzf_projected(x: i32, y: i32, z16: i32, f16: i32) -> u64 {
    (x as i64 as u64) | (((y as i64) << 16) as u64) | ((((z16 >> 4) as i64) << 32) as u64) | ((((f16 >> 4) as i64) << 56) as u64)
}

fn rgba_of(c: u64) -> [f32; 4] {
    let b = (c as u32).to_le_bytes();
    [b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32]
}

fn bytes_of(c: [f32; 4]) -> [u8; 4] {
    c.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

/// A thin quad along the segment a..b (one pixel across its shorter axis).
fn thin_quad(a: [f32; 2], b: [f32; 2]) -> [[f32; 2]; 4] {
    if (b[0] - a[0]).abs() >= (b[1] - a[1]).abs() { [a, b, [a[0], a[1] + 1.0], [b[0], b[1] + 1.0]] } else { [a, [a[0] + 1.0, a[1]], b, [b[0] + 1.0, b[1]]] }
}

impl Machine {
    // ---- the library's state

    /// Context 1 (the direct packet) or 2.
    fn gfx_ctx1(&self) -> bool {
        self.ram.r32(LIB_FLAGS) & 8 != 0
    }

    /// A GS register written (A+D or a REGLIST slot), with the engine's ALPHA / TEST state.
    fn gs_set(&mut self, reg: usize, v: u64) {
        self.gs_regs[reg] = v;
        match reg {
            ALPHA_1 | ALPHA_2 => self.gs_alpha = v,
            TEST_1 | TEST_2 => self.gs_test = v,
            _ => {}
        }
    }

    /// A register of the context the library writes (`reg` names context 1's).
    fn gs_set_ctx(&mut self, reg1: usize, v: u64) {
        let reg = if self.gfx_ctx1() { reg1 } else { reg1 + 1 };
        self.gs_set(reg, v);
    }

    /// The sine table's entry `i` (0x4000 a turn).
    fn gfx_table(&self, i: u32) -> f32 {
        let t = self.ram.r32(SINE_TABLE);
        self.ram.rf32(t.wrapping_add(4 * (i & 0x3fff)))
    }

    /// The sine and cosine of the game's angle `a` (0x10000 a turn) as the program reads them.
    fn gfx_sin_cos(&self, a: i32) -> (f32, f32) {
        let t = self.ram.r32(SINE_TABLE);
        let s = self.ram.rf32(t.wrapping_add(a.wrapping_add(2) as u32 & 0xfffc));
        let c = self.gfx_table(((a.wrapping_add(2) >> 2) as u32).wrapping_add(0x1000));
        (s, c)
    }

    /// The field's y halving (unless flag 0x200 or the frame mode).
    fn gfx_halved(&self, flags: u64) -> bool {
        flags & 0x200 == 0 && self.ram.r8(FRAME_MODE) == 0
    }

    fn gfx_half_y(&self, y: i32) -> i32 {
        y.wrapping_add(self.ram.ri16(FIELD_Y) as i32) / 2
    }

    /// The colour with the RGBAQ's Q, as the program writes RGBAQ.
    pub(super) fn gfx_rgbaq(&self, c: u64) -> u64 {
        c | self.ram.r64(RGBAQ_Q)
    }

    /// The texture entry's TEX0 (TCC from flag 0x1000 clear; its CLUT if it has one, CSA from 0x1f4e08 with flag
    /// 0x20000).
    fn gfx_tex0(&self, flags: u64) -> u64 {
        let e = self.ram.r32(TEX_ENTRY);
        let tcc = (flags & 0x1000 == 0) as u64;
        let mut v = self.ram.r16(e + 0x1c) as u64
            | (self.ram.r16(e + 0x20) as u64) << 14
            | (self.ram.r16(e + 0x1e) as u64) << 20
            | (self.ram.r8(e + 0x22) as u64) << 26
            | (self.ram.r8(e + 0x23) as u64) << 30
            | tcc << 34;
        let clut = self.ram.r32(e);
        if clut != 0 {
            let csa = if flags & 0x20000 != 0 { sx(self.ram.r32(CLUT_ENTRY)) } else { 0 };
            v |= (self.ram.r16(clut + 6) as u64) << 37 | (self.ram.r16(clut + 8) as u64) << 51 | csa << 56 | 0x2000_0000_0000_0000;
        }
        v
    }

    /// The texture rectangle's UVs in 1/16 texel (u0, u1, v0, v1; flipped by flags 0x20 / 0x40).
    pub(super) fn gfx_tex_rect(&self, flags: u64) -> (i32, i32, i32, i32) {
        let (u, v) = (self.ram.ri32(TEX_RECT), self.ram.ri32(TEX_RECT + 4));
        let (w, h) = (self.ram.ri32(TEX_RECT + 8), self.ram.ri32(TEX_RECT + 12));
        let mut u0 = u.wrapping_mul(16);
        let mut u1 = u0.wrapping_add(w.wrapping_mul(16)).wrapping_sub(1);
        let mut v0 = v.wrapping_mul(16);
        let mut v1 = v0.wrapping_add(h.wrapping_mul(16)).wrapping_sub(1);
        if flags & 0x20 != 0 {
            std::mem::swap(&mut u0, &mut u1);
        }
        if flags & 0x40 != 0 {
            std::mem::swap(&mut v0, &mut v1);
        }
        (u0, u1, v0, v1)
    }

    // ---- the draw list

    /// A textured strip of 4 vertices (`xyz` XYZF2 values, `uv` UV values) with the texture entry at 0x1f4e1c.
    pub(super) fn gfx_push_textured(&mut self, flags: u64, prim: u64, rgbaq: u64, uv: [u64; 4], xyz: [u64; 4], halved: bool) {
        let tex0 = self.gfx_tex0(flags);
        self.gs_set(PRIM, prim);
        self.gs_set_ctx(TEX0_1, tex0);
        self.gs_set(RGBAQ, rgbaq);
        self.gs_set(UV, uv[3]);
        self.gs_set(XYZF2, xyz[3]);
        let entry = self.ram.r32(TEX_ENTRY);
        let tex: Option<TexRef> = (entry != 0).then(|| self.tex_ref(entry)).flatten();
        self.draws.push(Draw2d {
            shade: None,
            xy: xyz.map(xy_of),
            uv: uv.map(uv_of),
            tex,
            rgba: bytes_of(rgba_of(rgbaq)),
            tex_alpha: flags & 0x1000 == 0,
            z: xyz.iter().map(|&v| z_of(v)).max().unwrap_or(0),
            prim: prim as u32,
            alpha: self.gs_alpha,
            halved,
        });
    }

    /// An untextured quad of one colour.
    fn gfx_push_flat(&mut self, xy: [[f32; 2]; 4], rgba: [f32; 4], z: u32, prim: u64, halved: bool) {
        self.draws.push(Draw2d {
            shade: None,
            xy,
            uv: [[0.0; 2]; 4],
            tex: None,
            rgba: bytes_of(rgba),
            tex_alpha: false,
            z,
            prim: prim as u32,
            alpha: self.gs_alpha,
            halved,
        });
    }

    /// A line between two XYZF2 vertices of colours `ca`, `cb` (RGBAQ values): flat (the second's colour, the GS's
    /// for a flat line) unless PRIM's IIP (bit 3), then in segments of the interpolated colour.
    fn gfx_push_line(&mut self, prim: u64, a: u64, b: u64, ca: u64, cb: u64, halved: bool) {
        self.gs_set(PRIM, prim);
        self.gs_set(RGBAQ, cb);
        self.gs_set(XYZF2, b);
        let (pa, pb) = (xy_of(a), xy_of(b));
        let z = z_of(a).max(z_of(b));
        let (ka, kb) = (rgba_of(ca), rgba_of(cb));
        let len = (pb[0] - pa[0]).abs().max((pb[1] - pa[1]).abs());
        let n = if prim & 8 != 0 && ka != kb { ((len / 2.0) as usize).clamp(1, 32) } else { 1 };
        for k in 0..n {
            let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
            let p0 = [pa[0] + (pb[0] - pa[0]) * t0, pa[1] + (pb[1] - pa[1]) * t0];
            let p1 = [pa[0] + (pb[0] - pa[0]) * t1, pa[1] + (pb[1] - pa[1]) * t1];
            let c = if n == 1 { kb } else { mix(ka, kb, (k as f32 + 0.5) / n as f32) };
            self.gfx_push_flat(thin_quad(p0, p1), c, z, prim, halved);
        }
    }

    /// An untextured strip of 4 vertices: flat (the last colour) unless PRIM's IIP, then in cells of the colour the
    /// GS interpolates over its two triangles (0, 1, 2) and (1, 2, 3).
    fn gfx_push_quad(&mut self, prim: u64, xyz: [u64; 4], cols: [u64; 4], halved: bool) {
        self.gs_set(PRIM, prim);
        self.gs_set(RGBAQ, cols[3]);
        self.gs_set(XYZF2, xyz[3]);
        let p = xyz.map(xy_of);
        let z = xyz.iter().map(|&v| z_of(v)).max().unwrap_or(0);
        let c = cols.map(rgba_of);
        if prim & 8 == 0 || c.iter().all(|k| *k == c[0]) {
            self.gfx_push_flat(p, c[3], z, prim, halved);
            return;
        }
        let nx = if c[0] != c[1] || c[2] != c[3] { (((p[1][0] - p[0][0]).abs() / 2.0) as usize).clamp(1, 32) } else { 1 };
        let ny = if c[0] != c[2] || c[1] != c[3] { (((p[2][1] - p[0][1]).abs() / 2.0) as usize).clamp(1, 32) } else { 1 };
        let at = |s: f32, t: f32| -> [f32; 2] {
            std::array::from_fn(|k| p[0][k] * (1.0 - s) * (1.0 - t) + p[1][k] * s * (1.0 - t) + p[2][k] * (1.0 - s) * t + p[3][k] * s * t)
        };
        for j in 0..ny {
            for i in 0..nx {
                let (s0, s1) = (i as f32 / nx as f32, (i + 1) as f32 / nx as f32);
                let (t0, t1) = (j as f32 / ny as f32, (j + 1) as f32 / ny as f32);
                let (s, t) = ((s0 + s1) / 2.0, (t0 + t1) / 2.0);
                let col: [f32; 4] = if s + t <= 1.0 {
                    std::array::from_fn(|k| c[0][k] + s * (c[1][k] - c[0][k]) + t * (c[2][k] - c[0][k]))
                } else {
                    std::array::from_fn(|k| c[3][k] + (1.0 - s) * (c[2][k] - c[3][k]) + (1.0 - t) * (c[1][k] - c[3][k]))
                };
                self.gfx_push_flat([at(s0, t0), at(s1, t0), at(s0, t1), at(s1, t1)], col, z, prim, halved);
            }
        }
    }

    /// A projection of the 3D point at `p` by the view x projection (0x17ac78) into `out` (x, y, z, fog ints, x / y
    /// in 1/16 pixel): visible when 0.
    pub(super) fn gfx_project(&mut self, out: u32, p: u32) -> u32 {
        self.f_17ac78(out, VIEW_PROJECTION, p, 0, 0, 0, 0, 0.0, 0.0)
    }

    /// The projected vertex at `out` with the Z offset of the flags' upper word (flag 0x100: that Z instead).
    pub(super) fn gfx_projected_z(&self, flags: u64, out: u32) -> i32 {
        let dz = hi(flags);
        if flags as u32 & 0x100 == 0 { dz.wrapping_mul(16).wrapping_add(self.ram.ri32(out + 8)) } else { dz << 4 }
    }

    // ---- the GS state

    /// 0x107804: three quadwords at `a0` (and the constant quadword 0x1f3e20) uploaded to VU1 by the direct packet
    /// (flag bit 3; else nothing): no GS register, nothing for the engine (it has no VU1).
    pub(crate) fn f_107804(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x10792c: four quadwords at `a0` (and the constant quadword 0x1f3e30) uploaded to VU1 by the direct packet:
    /// as 0x107804, nothing for the engine.
    pub(crate) fn f_10792c(&mut self, a0: u32) {
        let _ = a0;
    }

    /// 0x111738: the PRIM bits word's AA1 / FGE / ABE bits (5, 6, 7) set from a0, a1, a2 (the program's state the
    /// primitives OR into PRIM).
    pub(crate) fn f_111738(&mut self, a0: u64, a1: u64, a2: u64) {
        let v = self.ram.r64(PRIM_BITS) & !0xe0 | a0 << 5 | a1 << 6 | a2 << 7;
        self.ram.w64(PRIM_BITS, v);
    }

    /// 0x11176c: the alpha blending: PABE = a0, ALPHA_n by the blend form a1 (0..9, 0x11..0x19; another form
    /// leaves ALPHA's slot of the packet unwritten, so the GS gets whatever it held: the mirror keeps its value),
    /// FBA_n = 0.
    pub(crate) fn f_11176c(&mut self, a0: u64, a1: u32) {
        let form = match a1 {
            0 => Some(0x24),
            1 | 3 => Some(0x48),
            2 | 4 => Some(0x42),
            5 => Some(0x44),
            6 => Some(0x04),
            7 => Some(0x49),
            8 => Some(0x46),
            9 => Some(0x4a),
            0x11 | 0x13 => Some(0x58),
            0x12 | 0x14 => Some(0x52),
            0x15 => Some(0x54),
            0x16 => Some(0x14),
            0x17 => Some(0x59),
            0x18 => Some(0x56),
            0x19 => Some(0x5a),
            _ => None,
        };
        if let Some(f) = form {
            self.gs_set_ctx(ALPHA_1, f);
        }
        self.gs_set(PABE, a0);
        self.gs_set_ctx(FBA_1, 0);
    }

    /// 0x111af0: the alpha blending with a fixed alpha: PABE = a0, ALPHA_n by the form a1 (0..9) with FIX = a2
    /// (forms 0 and 9 without it; another form leaves ALPHA unwritten), FBA_n = 0.
    pub(crate) fn f_111af0(&mut self, a0: u64, a1: u32, a2: u64) {
        let fix = a2 << 32;
        let form = match a1 {
            0 => Some(0x24),
            1 | 3 => Some(fix | 0x68),
            2 | 4 => Some(fix | 0x62),
            5 => Some(fix | 0x64),
            6 => Some(fix | 0x24),
            7 => Some(fix | 0x69),
            8 => Some(fix | 0x66),
            9 => Some(0x6a),
            _ => None,
        };
        if let Some(f) = form {
            self.gs_set_ctx(ALPHA_1, f);
        }
        self.gs_set(PABE, a0);
        self.gs_set_ctx(FBA_1, 0);
    }

    /// 0x111e68: the alpha test (TEST_n): a0 the mode (bit 4 ATE, bits 8 / 12 DATE / DATM, bits 0..1 the fail
    /// method: 1 = RGB only, 2 = Z only, else frame only... as AFAIL 3 / 2 / 1), a1 ATST, a2 AREF, a3 the fail
    /// bits (all ORed as the program does, 8 bits each).
    pub(crate) fn f_111e68(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let afail: u64 = match a0 & 3 {
            1 => 3,
            2 => 2,
            _ => 1,
        };
        let m = a0 as i32;
        let v = ((m >> 4) & 1) as u64
            | ((a1 & 0xff) as u64) << 1
            | ((a2 & 0xff) as u64) << 4
            | ((a3 & 0xff) as u64) << 12
            | (((m >> 8) & 1) as u64) << 14
            | (((m >> 12) & 1) as u64) << 15
            | afail << 17
            | 0x10000;
        self.gs_set_ctx(TEST_1, v);
    }

    /// 0x1121b4: the texture cache flushed (TEXFLUSH = 0).
    pub(crate) fn f_1121b4(&mut self) {
        self.gs_set(TEXFLUSH, 0);
    }

    /// 0x112714: the colour clamp (COLCLAMP = a0).
    pub(crate) fn f_112714(&mut self, a0: u64) {
        self.gs_set(COLCLAMP, a0);
    }

    /// 0x1129bc: the frame's alpha correction (FBA_n = a0).
    pub(crate) fn f_1129bc(&mut self, a0: u64) {
        self.gs_set_ctx(FBA_1, a0);
    }

    /// 0x112c74: the texture alpha expansion (TEXA: TA0 = a0, AEM on, TA1 = a1).
    pub(crate) fn f_112c74(&mut self, a0: u32, a1: u64) {
        self.gs_set(TEXA, sx(a0) | 0x8000 | a1 << 32);
    }

    /// 0x112f24: the Z buffer (ZBUF_n: the base at 0x1f4260 in words / 32, PSMZ Z24, ZMSK = a0, the Z write mask).
    pub(crate) fn f_112f24(&mut self, a0: u64) {
        let base = self.ram.ri32(ZBUF_BASE) / 32;
        self.gs_set_ctx(ZBUF_1, base as i64 as u64 | 0x3100_0000 | a0 << 32);
    }

    /// 0x11320c: the texture filters (TEX1_n: MMAG = MMIN = a0 (bilinear when 1), MTBA on).
    pub(crate) fn f_11320c(&mut self, a0: u64) {
        self.gs_set_ctx(TEX1_1, a0 << 5 | a0 << 6 | 0x200);
    }

    /// 0x1137d4: the fog colour (FOGCOL: r, g, b).
    pub(crate) fn f_1137d4(&mut self, a0: u32, a1: u32, a2: u32) {
        self.gs_set(FOGCOL, (a0 & 0xff) as u64 | ((a1 & 0xff) as u64) << 8 | ((a2 & 0xff) as u64) << 16);
    }

    // ---- the fog's factors

    /// 0x113a94: the fog record at a0 [scale, offset, near, far] set from near f12 / far f13, and the fog value of
    /// the depth a1 (0xff nearer than near, 0 beyond far; the caller drops it).
    pub(crate) fn f_113a94(&mut self, a0: u32, a1: u32, f12: f32, f13: f32) {
        let d = a1 as i32 as f32;
        self.ram.wf32(a0 + 8, f12);
        self.ram.wf32(a0 + 0xc, f13);
        if d <= f12 || f13 <= d {
            return;
        }
        let span = f13 - f12;
        let scale = ((f13 + f12) * -255.0 / span + 255.0) * 0.5;
        self.ram.wf32(a0, scale);
        let offset = f13 * f12 * 255.0 / span;
        self.ram.wf32(a0 + 4, offset);
        let _fog = (offset / d + scale) as i32 & 0xff;
    }

    /// 0x113b3c: the fog record at a0 [scale, offset, near, far] set from near f12 / far f13.
    pub(crate) fn f_113b3c(&mut self, a0: u32, f12: f32, f13: f32) {
        self.ram.wf32(a0 + 8, f12);
        self.ram.wf32(a0 + 0xc, f13);
        let span = f13 - f12;
        self.ram.wf32(a0, ((f13 + f12) * -255.0 / span + 255.0) * 0.5);
        self.ram.wf32(a0 + 4, f13 * f12 * 255.0 / span);
    }

    /// 0x113b98: the fog's factors (0x1f476c / 0x1f477c) for the range starting at the distance from the point a1
    /// to the fog's reference point (0x1f4520) less f12 x 1000, 1000 deep (in doubles as the program).
    pub(crate) fn f_113b98(&mut self, a0: u32, a1: u32, f12: f32) {
        let _ = a0;
        let d: [f32; 3] = std::array::from_fn(|k| self.ram.rf32(a1 + 4 * k as u32) - self.ram.rf32(FOG_ORIGIN + 4 * k as u32));
        let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let near = ((dist as f64 + 0.0) - f12 as f64 * 1000.0) as f32;
        let far = ((near as f64 + 1000.0) - 0.0) as f32;
        self.ram.wf32(FOG_SCALE, ((far + near) * -255.0 / (far - near) + 255.0) * 0.5);
        self.ram.wf32(FOG_OFFSET, far * near * 255.0 / (far - near));
    }

    /// 0x113cdc: the fog's factors (0x1f476c / 0x1f477c) from the fog record at a0: near = f12 x its near (f12 x
    /// 5000 when its near is over 5000), its far.
    pub(crate) fn f_113cdc(&mut self, a0: u32, f12: f32) {
        let near0 = self.ram.rf32(a0 + 8);
        let near = if near0 as f64 > 5000.0 { (f12 as f64 * 5000.0) as f32 } else { f12 * near0 };
        let far = self.ram.rf32(a0 + 0xc);
        self.ram.wf32(FOG_SCALE, ((far + near) * -255.0 / (far - near) + 255.0) * 0.5);
        self.ram.wf32(FOG_OFFSET, far * near * 255.0 / (far - near));
    }

    /// 0x113dbc: the fog value of the depth f12 by the fog record at a0 (0xff nearer than its near, 0 beyond its
    /// far; the caller drops it): nothing stored.
    pub(crate) fn f_113dbc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
        let _ = (a1, a2, a3);
        if f12 <= self.ram.rf32(a0 + 8) || self.ram.rf32(a0 + 0xc) <= f12 {
            return;
        }
        let _fog = (self.ram.rf32(a0 + 4) / f12 + self.ram.rf32(a0)) as i32 & 0xff;
    }

    /// 0x113e10: the bytes +0x10..+0x12 of the record a0 (a colour's r, g, b) set.
    pub(crate) fn f_113e10(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.ram.w8(a0 + 0x10, a1 as u8);
        self.ram.w8(a0 + 0x11, a2 as u8);
        self.ram.w8(a0 + 0x12, a3 as u8);
    }

    /// 0x113e20: the two words at a0 copied to +0xc of a1 and of a2.
    pub(crate) fn f_113e20(&mut self, a0: u32, a1: u32, a2: u32) {
        let v = self.ram.r32(a0);
        self.ram.w32(a1 + 0xc, v);
        let v = self.ram.r32(a0 + 4);
        self.ram.w32(a2 + 0xc, v);
    }

    /// 0x113e34: the two words at a0 copied to +0xc and +0x1c of a1.
    pub(crate) fn f_113e34(&mut self, a0: u32, a1: u32) {
        let v = self.ram.r32(a0);
        self.ram.w32(a1 + 0xc, v);
        let v = self.ram.r32(a0 + 4);
        self.ram.w32(a1 + 0x1c, v);
    }

    // ---- 2D primitives (a0: flags, Z in the upper word; a1: x | y << 32; a2: w | h << 32; a3: colour)

    /// The 2D position (a1) with the origin and the field's halving: x, y and the halved flag.
    fn gfx_pos(&self, flags: u64, xy: u64) -> (i32, i32, bool) {
        let x = (xy as i32).wrapping_add(self.ram.ri32(ORIGIN));
        let y = hi(xy).wrapping_add(self.ram.ri32(ORIGIN + 4));
        (x, y, self.gfx_halved(flags))
    }

    /// 0x1143f8: a point at a1 in colour a3 (PRIM: the PRIM bits as they are): a one-pixel quad.
    pub(crate) fn f_1143f8(&mut self, a0: u64, a1: u64, a2: u32, a3: u32) {
        let _ = a2;
        let (x, mut y, halved) = self.gfx_pos(a0, a1);
        if halved {
            y = self.gfx_half_y(y);
        }
        let prim = self.ram.r64(PRIM_BITS);
        let rgbaq = self.gfx_rgbaq(sx(a3));
        let v = xyzf(x.wrapping_mul(16), y << 4, (((a0 as i64) >> 32) << 32) as u64);
        self.gs_set(PRIM, prim);
        self.gs_set(RGBAQ, rgbaq);
        self.gs_set(XYZF2, v);
        let p = xy_of(v);
        let xy = [p, [p[0] + 1.0, p[1]], [p[0], p[1] + 1.0], [p[0] + 1.0, p[1] + 1.0]];
        self.gfx_push_flat(xy, rgba_of(rgbaq), z_of(v), prim, halved);
    }

    /// The line from a1 by (w, h) of a2 in colour a3 (0x114754's body; `halved` given by a caller with field
    /// coordinates).
    fn gfx_line(&mut self, a0: u64, a1: u64, a2: u64, a3: u32, field: Option<bool>) {
        let (x, mut y0, mut halved) = self.gfx_pos(a0, a1);
        let mut y1 = y0.wrapping_add(hi(a2));
        if halved {
            y0 = self.gfx_half_y(y0);
            y1 = self.gfx_half_y(y1);
        }
        if let Some(h) = field {
            halved = h;
        }
        let z = (((a0 as i64) >> 32) << 32) as u64;
        let prim = self.ram.r64(PRIM_BITS) | 1;
        let c = self.gfx_rgbaq(sx(a3));
        let a = xyzf(x.wrapping_mul(16), y0 << 4, z);
        let b = xyzf(x.wrapping_add(a2 as i32).wrapping_mul(16), y1 << 4, z);
        self.gfx_push_line(prim, a, b, c, c, halved);
    }

    /// 0x114754: a line from a1 to a1 + a2 in colour a3.
    pub(crate) fn f_114754(&mut self, a0: u64, a1: u64, a2: u64, a3: u32) {
        self.gfx_line(a0, a1, a2, a3, None);
    }

    /// 0x114ae8: a Gouraud line from a1 to a1 + a2, colours a3's lower word to its upper.
    pub(crate) fn f_114ae8(&mut self, a0: u64, a1: u64, a2: u64, a3: u64) {
        let (x, mut y0, halved) = self.gfx_pos(a0, a1);
        let mut y1 = y0.wrapping_add(hi(a2));
        if halved {
            y0 = self.gfx_half_y(y0);
            y1 = self.gfx_half_y(y1);
        }
        let z = (((a0 as i64) >> 32) << 32) as u64;
        let prim = self.ram.r64(PRIM_BITS) | 9;
        let ca = self.gfx_rgbaq(sx(a3 as u32));
        let cb = self.gfx_rgbaq(((a3 as i64) >> 32) as u64);
        let a = xyzf(x.wrapping_mul(16), y0 << 4, z);
        let b = xyzf(x.wrapping_add(a2 as i32).wrapping_mul(16), y1 << 4, z);
        self.gfx_push_line(prim, a, b, ca, cb, halved);
    }

    /// The rectangle a1 .. a1 + a2's corners (strip order) with the flags' Z.
    fn gfx_rect(&self, a0: u64, a1: u64, a2: u64) -> ([u64; 4], bool) {
        let (x, mut y0, halved) = self.gfx_pos(a0, a1);
        let mut y1 = y0.wrapping_add(hi(a2));
        if halved {
            y0 = self.gfx_half_y(y0);
            y1 = self.gfx_half_y(y1);
        }
        let z = (((a0 as i64) >> 32) << 32) as u64;
        let (x0, x1) = (x.wrapping_mul(16), x.wrapping_add(a2 as i32).wrapping_mul(16));
        ([xyzf(x0, y0 << 4, z), xyzf(x1, y0 << 4, z), xyzf(x0, y1 << 4, z), xyzf(x1, y1 << 4, z)], halved)
    }

    /// 0x114eb8: a filled rectangle at a1, a2 in size, colour a3.
    pub(crate) fn f_114eb8(&mut self, a0: u64, a1: u64, a2: u64, a3: u32) {
        let (xyz, halved) = self.gfx_rect(a0, a1, a2);
        let prim = self.ram.r64(PRIM_BITS) | 4;
        let c = self.gfx_rgbaq(sx(a3));
        self.gfx_push_quad(prim, xyz, [c; 4], halved);
    }

    /// 0x115280: a Gouraud rectangle at a1, a2 in size, its corners' colours the four words at *0x1f4e20.
    pub(crate) fn f_115280(&mut self, a0: u64, a1: u64, a2: u64) {
        let (xyz, halved) = self.gfx_rect(a0, a1, a2);
        let prim = self.ram.r64(PRIM_BITS) | 0xc;
        let p = self.ram.r32(GOURAUD_COLOURS);
        let cols: [u64; 4] = std::array::from_fn(|k| self.gfx_rgbaq(self.ram.r32(p + 4 * k as u32) as u64));
        self.gfx_push_quad(prim, xyz, cols, halved);
    }

    /// 0x1156c0: a textured rectangle at a1 (the origin added unless flag 0x10000), a2 in size, colour a3, the
    /// texture entry at 0x1f4e1c and its rectangle at 0x1f4df8 (flipped by flags 0x20 / 0x40).
    pub(crate) fn f_1156c0(&mut self, a0: u64, a1: u64, a2: u64, a3: u32) {
        let mut x = a1 as i32;
        let mut y0 = hi(a1);
        if a0 & 0x10000 == 0 {
            x = x.wrapping_add(self.ram.ri32(ORIGIN));
            y0 = y0.wrapping_add(self.ram.ri32(ORIGIN + 4));
        }
        let mut y1 = y0.wrapping_add(hi(a2));
        let halved = self.gfx_halved(a0);
        if halved {
            y0 = self.gfx_half_y(y0);
            y1 = self.gfx_half_y(y1);
        }
        let (u0, u1, v0, v1) = self.gfx_tex_rect(a0);
        let z = (((a0 as i64) >> 32) << 32) as u64;
        let (x0, x1) = (x << 4, x.wrapping_add(a2 as i32).wrapping_mul(16));
        let xyz = [xyzf(x0, y0 << 4, z), xyzf(x1, y0 << 4, z), xyzf(x0, y1 << 4, z), xyzf(x1, y1 << 4, z)];
        let uv = [xyzf(u0, v0, 0), xyzf(u1, v0, 0), xyzf(u0, v1, 0), xyzf(u1, v1, 0)];
        let prim = self.ram.r64(PRIM_BITS) | 0x114;
        let c = self.gfx_rgbaq(sx(a3));
        self.gfx_push_textured(a0, prim, c, uv, xyz, halved);
    }

    /// 0x11630c: a turned textured rectangle centred on a1, a2 in size (turned by the angle at 0x1f4e18 with flag
    /// 0x80, else upright), colour a3, the corners' y scaled by the field's aspect (0x1f4458); the texture as
    /// 0x1156c0's.
    pub(crate) fn f_11630c(&mut self, a0: u64, a1: u64, a2: u64, a3: u64) {
        let w = ((a2 as i32) << 4) as f32;
        let h = (hi(a2) << 4) as f32;
        let (s, c) = if a0 & 0x80 == 0 { (self.gfx_table(0), self.gfx_table(0x1000)) } else { self.gfx_sin_cos(self.ram.rf32(TURN_ANGLE) as i32) };
        // each corner offset as the program computes it: in doubles, halved, truncated
        let half = |v: f32| (v as f64 * 0.5) as i32;
        let (nwc, hs) = (-w * c, h * s);
        let (nws, hc) = (-w * s, h * c);
        let (wc, ws) = (w * c, w * s);
        let dx = [half(nwc + hs), half(wc + hs), half(nwc - hs), half(wc - hs)];
        let k = self.ram.rf32(TURN_Y_SCALE);
        let dy = [half(nws - hc), half(ws - hc), half(nws + hc), half(ws + hc)].map(|d| (d as f32 * k) as i32);
        let mut y = hi(a1);
        let halved = self.gfx_halved(a0);
        if halved {
            y = self.gfx_half_y(y);
        }
        let cx = (a1 as i32).wrapping_add(self.ram.ri32(ORIGIN)).wrapping_mul(16);
        let cy = y.wrapping_add(self.ram.ri32(ORIGIN + 4)).wrapping_mul(16);
        let (u0, u1, v0, v1) = self.gfx_tex_rect(a0);
        let z = ((hi(a0) as i64) << 32) as u64;
        let xyz: [u64; 4] = std::array::from_fn(|i| xyzf(dx[i].wrapping_add(cx), dy[i].wrapping_add(cy), z));
        let uv = [xyzf(u0, v0, 0), xyzf(u1, v0, 0), xyzf(u0, v1, 0), xyzf(u1, v1, 0)];
        let prim = self.ram.r64(PRIM_BITS) | 0x114;
        let col = self.gfx_rgbaq(a3);
        self.gfx_push_textured(a0, prim, col, uv, xyz, halved);
    }

    /// 0x116c0c: a triangle strip of two vertices (a1 and a1 + a2, colour a3) under a GIF tag of 12 registers: no
    /// triangle, nothing drawn; PRIM, RGBAQ and XYZF2 are left as written.
    pub(crate) fn f_116c0c(&mut self, a0: u64, a1: u64, a2: u64, a3: u32) {
        let (x, mut y0, halved) = self.gfx_pos(a0, a1);
        let mut y1 = y0.wrapping_add(hi(a2));
        if halved {
            y0 = self.gfx_half_y(y0);
            y1 = self.gfx_half_y(y1);
        }
        let _ = y0;
        let z = (((a0 as i64) >> 32) << 32) as u64;
        let prim = self.ram.r64(PRIM_BITS) | 4;
        let c = self.gfx_rgbaq(sx(a3));
        self.gs_set(PRIM, prim);
        self.gs_set(RGBAQ, c);
        self.gs_set(XYZF2, xyzf(x.wrapping_add(a2 as i32).wrapping_mul(16), y1 << 4, z));
    }

    /// 0x116fa0: a circle of 16 lines (0x114754) around a1 (x | y << 32), radius a2, flags a0, colour a3.
    /// The signature's a1 is 32 bits but the program uses the whole register (y in its upper word): see
    /// `gfx_circle`, which takes it whole.
    pub(crate) fn f_116fa0(&mut self, a0: u64, a1: u32, a2: u64, a3: u64) {
        self.gfx_circle(a0, sx(a1), a2, a3);
    }

    /// 0x116fa0's body with its centre whole (x | y << 32).
    fn gfx_circle(&mut self, a0: u64, a1: u64, a2: u64, a3: u64) {
        // __floatdisf of the radius as an unsigned (the program's halving for the top bit)
        let radius = || if (a2 as i64) < 0 { (((a2 >> 1) | (a2 & 1)) as i64 as f32) * 2.0 } else { a2 as i64 as f32 };
        let k = self.ram.rf32(ANGLE_PER_DEGREE);
        let angle = |i: i32| (i as f32 * 360.0 * 0.0625 * k) as i32;
        let (cx, cy) = (a1 as i32, hi(a1));
        for i in 0..16 {
            let (s0, c0) = self.gfx_sin_cos(angle(i));
            let x0 = (radius() * c0) as i32;
            let y0 = (radius() * s0) as i32;
            let j = (i + 1) & 15;
            let (s1, c1) = self.gfx_sin_cos(angle(j));
            let x1 = (radius() * c1) as i32;
            let y1 = (radius() * s1) as i32;
            let xy = ((cy.wrapping_add(y0) as u32 as u64) << 32) | cx.wrapping_add(x0) as u32 as u64;
            let wh = ((y1.wrapping_sub(y0) as u32 as u64) << 32) | x1.wrapping_sub(x0) as u32 as u64;
            self.f_114754(a0, xy, wh, a3 as u32);
        }
    }

    // ---- 3D primitives (points projected by the view x projection)

    /// 0x117290: a line between the 3D points at a1 and a2 (nothing if either is not visible), Z the flags'
    /// upper word x 16 added (flag 0x100: that Z), colour a3. The signature's a0 is 32 bits but the program uses
    /// the whole register (its upper word): see `gfx_line3d`.
    pub(crate) fn f_117290(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.gfx_line3d(sx(a0), a1, a2, sx(a3), false);
    }

    /// 0x117290's / 0x117ac4's body with the flags whole; `gouraud`: colours a3's lower word to its upper.
    fn gfx_line3d(&mut self, a0: u64, a1: u32, a2: u32, a3: u64, gouraud: bool) {
        let (o0, o1) = (LOCALS, LOCALS + 0x10);
        if self.gfx_project(o0, a1) != 0 {
            return;
        }
        if self.f_17acdc(o1, a2, 0, 0, 0, 0, 0, 0.0, 0.0) != 0 {
            return;
        }
        let (z0, z1) = if a0 as u32 & 0x100 == 0 {
            let dz = hi(a0).wrapping_mul(16);
            (dz.wrapping_add(self.ram.ri32(o0 + 8)), dz.wrapping_add(self.ram.ri32(o1 + 8)))
        } else {
            (hi(a0) << 4, hi(a0) << 4)
        };
        let a = xyzf_projected(self.ram.ri32(o0), self.ram.ri32(o0 + 4), z0, self.ram.ri32(o0 + 0xc));
        let b = xyzf_projected(self.ram.ri32(o1), self.ram.ri32(o1 + 4), z1, self.ram.ri32(o1 + 0xc));
        let (prim, ca, cb) = if gouraud {
            (self.ram.r64(PRIM_BITS) | 9, self.gfx_rgbaq(sx(a3 as u32)), self.gfx_rgbaq(((a3 as i64) >> 32) as u64))
        } else {
            let c = self.gfx_rgbaq(a3);
            (self.ram.r64(PRIM_BITS) | 1, c, c)
        };
        // projected coordinates are the field's, as the engine's 3D draws
        self.gfx_push_line(prim, a, b, ca, cb, true);
    }

    /// 0x117ac4: a Gouraud line between the 3D points at a1 and a2, colours a3's lower word to its upper, Z as
    /// 0x117290's. The signature's a0 and a3 are 32 bits but the program uses both whole: see `gfx_line3d`.
    pub(crate) fn f_117ac4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.gfx_line3d(sx(a0), a1, a2, sx(a3), true);
    }

    /// 0x118688: a turned textured rectangle (the billboard) centred on the 3D point at a1 (nothing if not
    /// visible or off the screen's guard band), its size the floats at 0x1f4d88 scaled by the depth (0x117efc),
    /// turned by the angle at 0x1f4e18 with flag 0x80, Z as 0x117290's, colour a3, the texture as 0x1156c0's.
    /// a0 is the program's whole 64-bit register (its high word the Z offset, see `gfx_billboard`).
    pub(crate) fn f_118688(&mut self, a0: u64, a1: u32, a2: u32, a3: u32) {
        let _ = a2;
        self.gfx_billboard(a0, a1, sx(a3));
    }

    /// 0x118688's body with the flags whole.
    fn gfx_billboard(&mut self, a0: u64, a1: u32, a3: u64) {
        let o = LOCALS;
        if self.gfx_project(o, a1) != 0 {
            return;
        }
        let dist = self.ram.rf32(SCREEN_DISTANCE);
        let (sw, sh) = (self.ram.rf32(BILLBOARD_SIZE) * dist, self.ram.rf32(BILLBOARD_SIZE + 4) * dist);
        self.f_117efc(o + 0x20, o + 0x24, sw, sh);
        let (w, h) = (self.ram.ri32(o + 0x20), self.ram.ri32(o + 0x24));
        let cx = self.ram.ri32(ORIGIN).wrapping_mul(16).wrapping_add(self.ram.ri32(o));
        let gx = (self.ram.ri16(SCREEN_SIZE) as i32).wrapping_add(w) >> 1;
        if cx < (0x800 - gx).wrapping_mul(16) || (gx + 0x800).wrapping_mul(16) < cx {
            return;
        }
        let cy = self.ram.ri32(ORIGIN + 4).wrapping_mul(16).wrapping_add(self.ram.ri32(o + 4));
        let gy = (self.ram.ri16(SCREEN_SIZE + 2) as i32).wrapping_add(h) >> 1;
        if cy < (0x800 - gy).wrapping_mul(16) || (gy + 0x800).wrapping_mul(16) < cy {
            return;
        }
        let (s, c) = if a0 as u32 & 0x80 != 0 { self.gfx_sin_cos(self.ram.rf32(TURN_ANGLE) as i32) } else { (self.gfx_table(0), self.gfx_table(0x1000)) };
        // each corner offset truncated, halved and truncated again (single precision)
        let half = |v: f32| ((v as i32) as f32 * 0.5) as i32;
        let (wf, hf) = (w as f32, h as f32);
        let (nwc, hs) = (-wf * c, hf * s);
        let (nws, hc) = (-wf * s, hf * c);
        let (wc, ws) = (wf * c, wf * s);
        let dx = [half(nwc + hs), half(wc + hs), half(nwc - hs), half(wc - hs)];
        let k = self.ram.rf32(TURN_Y_SCALE);
        let dy = [half(nws - hc), half(ws - hc), half(nws + hc), half(ws + hc)].map(|d| (d as f32 * k) as i32);
        let z = self.gfx_projected_z(a0, o);
        let f = self.ram.ri32(o + 0xc);
        let (u0, u1, v0, v1) = self.gfx_tex_rect(a0);
        let xyz: [u64; 4] = std::array::from_fn(|i| xyzf_projected(dx[i].wrapping_add(cx), dy[i].wrapping_add(cy), z, f));
        let uv = [xyzf(u0, v0, 0), xyzf(u1, v0, 0), xyzf(u0, v1, 0), xyzf(u1, v1, 0)];
        let prim = self.ram.r64(PRIM_BITS) | 0x114;
        let col = self.gfx_rgbaq(a3);
        self.gfx_push_textured(a0, prim, col, uv, xyz, true);
    }

    /// 0x11900c: the axes of the matrix at a1 (its rows 0..2 x f12 from its row 3) as Gouraud 3D lines (0x117ac4):
    /// x red, y green, z blue.
    pub(crate) fn f_11900c(&mut self, a0: u32, a1: u32, f12: f32) {
        let end = LOCALS + 0x140;
        let colours: [u64; 3] = [0xff_8000_00ff, 0xff00_8000_ff00, 0xff_0000_80ff_0000];
        for (k, &c) in colours.iter().enumerate() {
            let row = a1 + 0x10 * k as u32;
            for i in 0..4 {
                let v = self.ram.rf32(row + 4 * i) * f12 + self.ram.rf32(a1 + 0x30 + 4 * i);
                self.ram.wf32(end + 4 * i, v);
            }
            self.gfx_line3d(sx(a0), a1 + 0x30, end, c, true);
        }
    }

    /// 0x119148: a 3D cross at the point a1 (three lines 2 x f12 long along x, y, z; 0x117290), flags a0, colour a2.
    pub(crate) fn f_119148(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let (p0, p1) = (LOCALS + 0x100, LOCALS + 0x110);
        for axis in 0..3 {
            for i in 0..4u32 {
                let v = self.ram.rf32(a1 + 4 * i);
                let (lo, up) = if i == axis { (v - f12, f12 + v) } else { (v, v) };
                self.ram.wf32(p0 + 4 * i, lo);
                self.ram.wf32(p1 + 4 * i, up);
            }
            self.f_117290(a0, p0, p1, a2);
        }
    }

    /// 0x119278: a box from the corner a2 to the corner a3 (vectors) placed by the matrix a1: its bottom and top as
    /// one strip of 10 points (0x11767c) and the three other sides' edges (0x117290), flags a0, colour a4.
    pub(crate) fn f_119278(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        let b = LOCALS + 0x200;
        let mn: [f32; 3] = std::array::from_fn(|k| self.ram.rf32(a2 + 4 * k as u32));
        let mx: [f32; 3] = std::array::from_fn(|k| self.ram.rf32(a3 + 4 * k as u32));
        let corners: [(u32, [f32; 3]); 8] = [
            (0x00, [mn[0], mn[1], mn[2]]),
            (0x10, [mx[0], mn[1], mn[2]]),
            (0x20, [mx[0], mx[1], mn[2]]),
            (0x30, [mn[0], mx[1], mn[2]]),
            (0x50, [mn[0], mn[1], mx[2]]),
            (0x60, [mx[0], mn[1], mx[2]]),
            (0x70, [mx[0], mx[1], mx[2]]),
            (0x80, [mn[0], mx[1], mx[2]]),
        ];
        let m: [[f32; 4]; 4] = std::array::from_fn(|r| std::array::from_fn(|c| self.ram.rf32(a1 + 16 * r as u32 + 4 * c as u32)));
        for (off, p) in corners {
            let v = [p[0], p[1], p[2], 1.0];
            for c in 0..4 {
                let o = m[0][c] * v[0] + m[1][c] * v[1] + m[2][c] * v[2] + m[3][c] * v[3];
                self.ram.wf32(b + off + 4 * c as u32, o);
            }
        }
        self.ram.copy(b + 0x40, b, 16);
        self.ram.copy(b + 0x90, b + 0x50, 16);
        self.f_11767c(a0, b, 10, a4);
        self.f_117290(a0, b + 0x10, b + 0x60, a4);
        self.f_117290(a0, b + 0x20, b + 0x70, a4);
        self.f_117290(a0, b + 0x30, b + 0x80, a4);
    }

    /// 0x119510: a circle of 16 lines (0x114754, flag 0x200: the projected field coordinates as they are) around the
    /// 3D point a1, radius f12 scaled by the depth (0x117edc), Z the point's unless flag 0x100, colour a2. The
    /// signature's a0 is 32 bits but the program uses it whole: see `gfx_circle3d`.
    pub(crate) fn f_119510(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        self.gfx_circle3d(sx(a0), a1, a2, f12);
    }

    /// 0x119510's body with the flags whole.
    fn gfx_circle3d(&mut self, a0: u64, a1: u32, a2: u32, f12: f32) {
        let o = LOCALS;
        if self.gfx_project(o, a1) != 0 {
            return;
        }
        let dist = self.ram.rf32(SCREEN_DISTANCE);
        self.f_117edc(o + 0x20, VIEW_PROJECTION, f12 * dist, 0.0);
        let mut flags = a0;
        if flags as u32 & 0x100 == 0 {
            let z = ((self.ram.ri32(o + 8) as i64 >> 4) << 32) as u64;
            flags = z | (sx(flags as u32) | 0x100) & 0xffff_ffff;
        }
        flags = ((((flags as i64) >> 32) << 32) as u64) | (sx(flags as u32) | 0x200) & 0xffff_ffff;
        let r = (self.ram.ri32(o + 0x20) >> 4) as f32;
        let k = self.ram.rf32(TURN_Y_SCALE);
        let mut px = (r * self.gfx_table(0x1000)) as i32;
        let mut py = (((r * self.gfx_table(0)) as i32) as f32 * k) as i32;
        let kd = self.ram.rf32(ANGLE_PER_DEGREE_2);
        let (cx, cy) = (self.ram.ri32(o) >> 4, self.ram.ri32(o + 4) >> 4);
        for i in 0..16 {
            let j = (i + 1) & 15;
            let a = (j as f32 * 360.0 * 0.0625 * kd) as i32;
            let idx = (a.wrapping_add(2) >> 2) as u32;
            let nx = (r * self.gfx_table(idx.wrapping_add(0x1000))) as i32;
            let ny = (((r * self.gfx_table(idx)) as i32) as f32 * k) as i32;
            let xy = ((cy.wrapping_add(py) as u32 as u64) << 32) | cx.wrapping_add(px) as u32 as u64;
            let wh = ((ny.wrapping_sub(py) as u32 as u64) << 32) | nx.wrapping_sub(px) as u32 as u64;
            // projected coordinates are the field's, as the engine's 3D draws
            self.gfx_line(flags, xy, wh, a2, Some(true));
            px = nx;
            py = ny;
        }
    }

    /// 0x11978c: a grid of 2 a2 x 2 a2 cells in the plane chosen by a3 (0 / 1: y-z, 2 / 3: x-z, 4 / 5: x-y; its
    /// colour by the plane), spanning -size .. size of the vector a1's x and z, each cell two 3D lines (0x117290)
    /// and a strip of its 4 corners (0x11767c), flags a0.
    pub(crate) fn f_11978c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let b = LOCALS + 0x300;
        // another plane leaves the colour (a saved register) and the corners as they were
        let colour: u32 = match a3 {
            0 | 1 => 0x8032_3264,
            2 | 3 => 0x8032_6432,
            4 | 5 => 0x8064_3232,
            _ => 0,
        };
        let n = a2 as i32;
        let cells = n.wrapping_mul(2);
        for s2 in 0..cells.max(0) {
            for s1 in 0..cells {
                if a3 < 6 {
                    let (sx_, sz) = (self.ram.rf32(a1), self.ram.rf32(a1 + 8));
                    let nf = n as f32;
                    let (dx, dz) = (sx_ / nf, sz / nf);
                    let a = -sx_ + dx * s2 as f32;
                    let bb = -sz + dz * s1 as f32;
                    let a_1 = -sx_ + dx * (s2 + 1) as f32;
                    let b_1 = -sz + dz * (s1 + 1) as f32;
                    let pts: [[f32; 3]; 4] = match a3 {
                        0 | 1 => [[0.0, a, bb], [0.0, a_1, bb], [0.0, a, b_1], [0.0, a_1, b_1]],
                        2 | 3 => [[a, 0.0, bb], [a_1, 0.0, bb], [a, 0.0, b_1], [a_1, 0.0, b_1]],
                        _ => [[a, bb, 0.0], [a_1, bb, 0.0], [a, b_1, 0.0], [a_1, b_1, 0.0]],
                    };
                    for (i, p) in pts.iter().enumerate() {
                        let at = b + 0x10 * i as u32;
                        self.ram.wf32(at, p[0]);
                        self.ram.wf32(at + 4, p[1]);
                        self.ram.wf32(at + 8, p[2]);
                        self.ram.wf32(at + 12, 1.0);
                    }
                }
                self.f_117290(a0, b, b + 0x10, colour);
                self.f_117290(a0, b, b + 0x20, colour);
                self.f_11767c(0, b, 4, colour);
            }
        }
    }

    // ---- the packet's control

    /// 0x11c2d8: the direct packet (0x1f4328) closed and sent by DMA: packet bookkeeping only, nothing for the
    /// engine (no other state changes).
    pub(crate) fn f_11c2d8(&mut self) {}

    /// 0x11cc80: the immediate packet's mode on (flag bit 0 of 0x1f4320; the DMA wait and the buffer's reset left
    /// out).
    pub(crate) fn f_11cc80(&mut self) {
        let v = self.ram.r32(LIB_FLAGS) | 1;
        self.ram.w32(LIB_FLAGS, v);
    }

    /// 0x11ccd4: the immediate packet's mode off (flag bit 0 of 0x1f4320 cleared; the flush and the DMA wait left
    /// out).
    pub(crate) fn f_11ccd4(&mut self) {
        let v = self.ram.r32(LIB_FLAGS) & 0xffff_fffe;
        self.ram.w32(LIB_FLAGS, v);
    }

    /// 0x11e4c4: the colour state (0x1f4310: r, g, b, a halfwords; 0x1f4318 q) set from a0..a3 (a negative one
    /// keeps its value) and f12 (kept when negative), and its RGBAQ (q's bits in the upper word) written to the two
    /// packet templates' slots (0x1f49c0, 0x1f4b30).
    pub(crate) fn f_11e4c4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
        let mut ch = [0i64; 4];
        for (k, &a) in [a0, a1, a2, a3].iter().enumerate() {
            let at = COLOUR_STATE + 2 * k as u32;
            ch[k] = if (a as i32) < 0 {
                self.ram.ri16(at) as i64
            } else {
                self.ram.w16(at, a as u16);
                a as i32 as i64
            };
        }
        let q = if 0.0 <= f12 {
            self.ram.wf32(COLOUR_STATE + 8, f12);
            f12
        } else {
            self.ram.rf32(COLOUR_STATE + 8)
        };
        let c = (ch[0] | ch[1] << 8 | ch[2] << 16 | ch[3] << 24) as u64;
        let v = c | (q.to_bits() as u64) << 32;
        self.ram.w64(COLOUR_RGBAQ[0], v);
        self.ram.w64(COLOUR_RGBAQ[1], v);
    }

    /// 0x11fac8: the program's fatal error: its message printed (printf), then a break (the port carries on).
    pub(crate) fn f_11fac8(&mut self) {
        self.f_1ebbd8(0);
        log::warn!("br3: program fatal error (0x11fac8)");
    }

    // ---- angles to directions

    /// 0x121170: the direction of the angles a1 (about y) and a2 (elevation) into the vector a0: (cos a1 cos a2,
    /// sin a2, sin a1 cos a2, 1).
    pub(crate) fn f_121170(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let _ = f12;
        let (i, j) = ((a1 as i32).wrapping_add(2) >> 2, (a2 as i32).wrapping_add(2) >> 2);
        let cj = self.gfx_table((j as u32).wrapping_add(0x1000));
        let x = self.gfx_table((i as u32).wrapping_add(0x1000)) * cj;
        self.ram.wf32(a0, x);
        let y = self.gfx_table(j as u32);
        self.ram.wf32(a0 + 4, y);
        let z = self.gfx_table(i as u32) * cj;
        self.ram.wf32(a0 + 8, z);
        self.ram.wf32(a0 + 0xc, 1.0);
    }

    /// 0x1211fc: as 0x121170, the direction scaled by f12 (w 1).
    pub(crate) fn f_1211fc(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let (i, j) = ((a1 as i32).wrapping_add(2) >> 2, (a2 as i32).wrapping_add(2) >> 2);
        let cj = self.gfx_table((j as u32).wrapping_add(0x1000));
        let x = self.gfx_table((i as u32).wrapping_add(0x1000)) * cj;
        let y = self.gfx_table(j as u32);
        let z = self.gfx_table(i as u32) * cj;
        self.ram.wf32(a0, x * f12);
        self.ram.wf32(a0 + 4, y * f12);
        self.ram.wf32(a0 + 8, z * f12);
        self.ram.wf32(a0 + 0xc, 1.0);
    }
}
