//! The PS2 game's code ported by address (engine addition, `prog`): the trail effects (0x1a5ca0..0x1a7dfc). The
//! task 0x1a5ca0 (0x80 bytes, started by the effect command 30 of 0x191f2c and by the ops 1d.1c..1d.1f) follows a
//! point (a model node's position, +0x48), keeps a ring of points smoothed by a quadratic B-spline (0x1a5fc0) and
//! draws them as a ribbon facing the camera with a rounded cap at its head: Gouraud with a centre line (0x1a6104,
//! the cap 0x1a7204) or flat in one colour (0x1a6a88, the cap 0x1a7824), fading out when it ends.
//!
//! The task's data: +0 the followed point now, +0x10 the one before, +0x20 / +0x30 the centre / edge colours
//! (floats, alpha in w), +0x40 the style (0 centre line, else flat), +0x44 the state (0 waiting, 1 running, 0xf0
//! fading, 0xf1 ending), +0x48 the followed point, +0x4c the ring of points (+0x50 entries), +0x54 the points in
//! it, +0x58 the points added a frame, +0x5c the newest point's index (and state 0's "started" flag), +0x60 the
//! width, +0x64 the tail's width (fraction), +0x68 the fade, +0x6c the frames to wait, +0x70 the frames to run,
//! +0x74 the word that ends it when not 0.
//!
//! The GIF packets these build (their tags, the DMA bookkeeping at 0x1f4328 / 0x1f4444) are left out as elsewhere
//! (GFX): each triangle the GS would draw (a vertex whose ADC bit is clear kicking the last three) becomes a
//! `Draw2d` (w3d's `trail_triangle`).
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return, clippy::too_many_arguments)]

use super::super::Machine;

/// The view x projection matrix the effects project with.
const VIEW_PROJECTION: u32 = 0x001f_4590;
/// The camera's direction.
const CAMERA_DIR: u32 = 0x001f_4510;
/// The PRIM bits every primitive takes.
const PRIM_BITS: u32 = 0x001f_4e10;
/// The halfword set while the game is paused.
const PAUSED: u32 = 0x001f_4058;
/// The pointer to the sine table (gp - 0x7a1c).
const SINE_TABLE: u32 = 0x0020_c4d4;
/// The heap pool the ring of points comes from.
const POOL: u32 = 0x001f_4e78;

/// xyz scaled by `s`, w kept (VMULx.xyz).
fn vscale(v: [f32; 4], s: f32) -> [f32; 4] {
    [v[0] * s, v[1] * s, v[2] * s, v[3]]
}

fn vadd(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

fn vsub(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

/// The program's normalize macro: xyz scaled by 1 / length (VSQRT of x*x + y*y + z*z, VDIV), w 0.
fn vnorm(v: [f32; 4]) -> [f32; 4] {
    let sq = (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2];
    let q = super::ps2_div(1.0, sq.abs().sqrt());
    [v[0] * q, v[1] * q, v[2] * q, 0.0]
}

/// The program's outer product macro (VOPMULA / VOPMSUB, then w cleared): a x b.
fn vcross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[1] * b[2] - b[1] * a[2], a[2] * b[0] - b[2] * a[0], a[0] * b[1] - b[0] * a[1], 0.0]
}

/// A colour vector as the RGBAQ register's packed form takes it (VFTOI0, the low byte of each field).
fn rgba(c: [f32; 4]) -> u32 {
    let i = c.map(|x| (x as i32 as u32) & 0xff);
    i[0] | i[1] << 8 | i[2] << 16 | i[3] << 24
}

/// Signed remainder as the program's `div` gives it (0 for a zero divisor: the trap is dropped).
fn rem(a: i32, b: i32) -> i32 {
    if b == 0 {
        0
    } else {
        a.wrapping_rem(b)
    }
}

/// One vertex of a trail's GIF packet: its projected position (Z with the offset), the colour it takes, ADC.
type Vert = ([i32; 4], u32, bool);

impl Machine {
    /// The ring's point `i`.
    fn w4e_point(&self, t: u32, i: i32) -> [f32; 4] {
        let buf = self.ram.r32(t + 0x4c);
        self.ram.rv4(buf.wrapping_add((i as u32) << 4))
    }

    /// A point through the view x projection (0x17ac78 with 0x1f4590), its Z offset by `dz` (the packet adds a0's
    /// upper word x 16), the clip history `hist` shifted in; ADC when this point or the one before was clipped, or
    /// `force`.
    fn w4e_vertex(&mut self, p: [f32; 4], dz: i32, hist: &mut u32, force: bool, colour: u32) -> Vert {
        let m = self.m4(VIEW_PROJECTION);
        self.vu0_set_matrix(&m);
        let (mut o, flags) = self.vu0_vertex(&m, p);
        *hist <<= 1;
        if flags != 0 {
            *hist |= 1;
        }
        let adc = force || *hist & 3 != 0;
        o[2] = o[2].wrapping_add(dz);
        (o, colour, adc)
    }

    /// The triangles a strip (or a fan, `fan`) of vertices makes on the GS: each vertex from the third whose ADC
    /// is clear draws one with the two before (a fan: with the first and the one before).
    fn w4e_draw(&mut self, prim: u32, v: &[Vert], fan: bool) {
        for k in 2..v.len() {
            if v[k].2 {
                continue;
            }
            let a = if fan { 0 } else { k - 2 };
            let (p0, p1, p2) = (v[a].0, v[k - 1].0, v[k].0);
            self.trail_triangle(prim, [&p0, &p1, &p2], [v[a].1, v[k - 1].1, v[k].1]);
        }
    }

    /// The camera's direction normalized and the ribbon's side at the point pair (i, j): (point i - point j)
    /// normalized, crossed with the camera's direction, normalized.
    fn w4e_side(&self, t: u32, cam: [f32; 4], i: i32, j: i32) -> [f32; 4] {
        let d = vnorm(vsub(self.w4e_point(t, i), self.w4e_point(t, j)));
        vnorm(vcross(d, cam))
    }

    /// The (cos, sin) of the cap's angle `f20` (0x10000 a turn) as the program looks them up.
    fn w4e_cos_sin(&self, f20: f32) -> (f32, f32) {
        let i = ((f20 as i32).wrapping_add(2) >> 2) as u32;
        let tab = self.ram.r32(SINE_TABLE);
        let c = self.ram.rf32(tab.wrapping_add(((i.wrapping_add(0x1000)) & 0x3fff) << 2));
        let s = self.ram.rf32(tab.wrapping_add((i & 0x3fff) << 2));
        (c, s)
    }

    /// 0x1a5ca0: the trail task's update (a1 the message: 1, or 0x800 while 0x1f4220 is 0x1000, ends it at once,
    /// result 1). State 0: waits +0x6c frames (unpaused) following the point (+0 now, +0x10 before), then 1.
    /// State 1: unpaused, the ring gets this frame's points (0x1a5fc0) and the point moves on, +0x70 counts down;
    /// with points it is drawn (alpha blend form 1, alpha test (0x11, 7), Z written; +0x40 0: 0x1a6104 / 0x1a7204,
    /// else 0x1a6a88 / 0x1a7824); +0x70 run out or the word +0x74 points at set: state 0xf0, +0x70 = +0x50 / 2 + 1.
    /// State 0xf0: the fade +0x68 = +0x70 / +0x50 (counting down, unpaused; below 0 state 0xf1), drawn. State 0xf1:
    /// the ring freed, the task ended. 0.
    pub(crate) fn f_1a5ca0(&mut self, a0: u32, a1: u32) -> u32 {
        let s0 = a0;
        if a1 != 0 {
            if a1 & 1 == 0 {
                if a1 & 0x800 == 0 {
                    return 0;
                }
                if self.ram.r32(0x001f_4220) != 0x1000 {
                    return 0;
                }
            }
            self.ram.w32(s0 + 0x44, 0xf1);
            return 1;
        }
        let state = self.ram.ri32(s0 + 0x44);
        match state {
            1 => {
                if self.ram.ri16(PAUSED) == 0 {
                    self.f_1a5fc0(s0);
                    self.ram.copy(s0 + 0x10, s0, 16);
                    let p = self.ram.r32(s0 + 0x48);
                    self.ram.copy(s0, p, 16);
                    let n = self.ram.ri32(s0 + 0x70);
                    if n >= 0 {
                        self.ram.wi32(s0 + 0x70, n.wrapping_sub(1));
                    }
                }
                if self.ram.ri32(s0 + 0x54) > 0 {
                    self.w4e_draw_all(s0);
                }
                let end = self.ram.r32(s0 + 0x70) == 0 || {
                    let w = self.ram.r32(s0 + 0x74);
                    self.ram.r32(w) != 0
                };
                if end {
                    self.ram.w32(s0 + 0x44, 0xf0);
                    let n = self.ram.ri32(s0 + 0x50);
                    self.ram.wi32(s0 + 0x70, n / 2 + 1);
                }
                0
            }
            0 => {
                if self.ram.ri16(PAUSED) != 0 {
                    return 0;
                }
                if self.ram.r32(s0 + 0x5c) == 0 {
                    let p = self.ram.r32(s0 + 0x48);
                    self.ram.copy(s0 + 0x10, p, 16);
                    let p = self.ram.r32(s0 + 0x48);
                    self.ram.copy(s0, p, 16);
                    self.ram.w32(s0 + 0x5c, 1);
                }
                self.ram.copy(s0 + 0x10, s0, 16);
                let p = self.ram.r32(s0 + 0x48);
                self.ram.copy(s0, p, 16);
                let n = self.ram.ri32(s0 + 0x6c).wrapping_sub(1);
                self.ram.wi32(s0 + 0x6c, n);
                if n <= 0 {
                    self.ram.w32(s0 + 0x5c, 0);
                    self.ram.w32(s0 + 0x44, 1);
                }
                0
            }
            0xf0 => {
                if self.ram.ri16(PAUSED) == 0 {
                    let f = super::ps2_div(self.ram.ri32(s0 + 0x70) as f32, self.ram.ri32(s0 + 0x50) as f32);
                    self.ram.wf32(s0 + 0x68, f);
                    let n = self.ram.ri32(s0 + 0x70).wrapping_sub(1);
                    self.ram.wi32(s0 + 0x70, n);
                    if n < 0 {
                        self.ram.w32(s0 + 0x44, 0xf1);
                    }
                }
                self.w4e_draw_all(s0);
                0
            }
            0xf1 => {
                let b = self.ram.r32(s0 + 0x4c);
                self.f_123424(POOL, b);
                self.f_1254ac(s0);
                0
            }
            _ => 0,
        }
    }

    /// 0x1a5ca0's drawing: the blend state, then the ribbon and its cap by the style +0x40, the packet flushed.
    fn w4e_draw_all(&mut self, s0: u32) {
        const A0: u64 = 0x00ff_ffff_0000_0000;
        self.f_11176c(0, 1);
        self.f_111e68(0x11, 7, 0, 0);
        self.f_112f24(1);
        if self.ram.r32(s0 + 0x40) == 0 {
            self.f_1a6104(A0, s0);
            self.f_1a7204(A0, s0);
        } else {
            self.f_1a6a88(A0, s0);
            self.f_1a7824(A0, s0);
        }
        self.f_11c2d8();
    }

    /// 0x1a5fc0: this frame's +0x58 points put in the trail's ring (from the newest index +0x5c on, wrapping at
    /// +0x50, the count +0x54 growing to +0x50): the quadratic B-spline of the point before (+0x10), now (+0) and
    /// the followed point (+0x48) at t = k / +0x58 (0.5 (1 - t)^2, (1 - t) t + 0.5, 0.5 t^2); then the followed
    /// point itself at the index after them, which becomes +0x5c.
    pub(crate) fn f_1a5fc0(&mut self, a0: u32) {
        let n = self.ram.ri32(a0 + 0x58);
        let step = super::ps2_div(1.0, n as f32);
        let mut a2 = self.ram.ri32(a0 + 0x5c);
        let mut t = 0.0f32;
        if n > 0 {
            let src = self.ram.r32(a0 + 0x48);
            let buf = self.ram.r32(a0 + 0x4c);
            let cap = self.ram.ri32(a0 + 0x50);
            let mut k = 0;
            while k < n {
                let u = 1.0 - t;
                let p0 = vscale(self.ram.rv4(a0 + 0x10), u * u * 0.5);
                let p1 = vscale(self.ram.rv4(a0), u * t + 0.5);
                let p2 = vscale(self.ram.rv4(src), t * t * 0.5);
                let s = vadd(vadd(p0, p1), p2);
                self.ram.wv4(buf.wrapping_add((a2 as u32) << 4), s);
                let c = self.ram.ri32(a0 + 0x54);
                if c < cap {
                    self.ram.wi32(a0 + 0x54, c + 1);
                }
                a2 = rem(a2.wrapping_add(1), self.ram.ri32(a0 + 0x50));
                k += 1;
                t += step;
            }
        }
        let dst = ((a2 as u32) << 4).wrapping_add(self.ram.r32(a0 + 0x4c));
        let src = self.ram.r32(a0 + 0x48);
        self.ram.copy(dst, src, 16);
        self.ram.wi32(a0 + 0x5c, a2);
    }

    /// The first point of a ribbon (0x1a6104 / 0x1a6a88): the oldest index (the full ring: after the newest, else
    /// 1) and the one after it, the side there and the edge pair at the oldest point (width +0x60 x +0x64).
    fn w4e_ribbon_start(&self, t: u32, cam: [f32; 4]) -> (i32, i32, [f32; 4], [f32; 4], [f32; 4]) {
        let n = self.ram.ri32(t + 0x54);
        let s4 = if n == self.ram.ri32(t + 0x50) { rem(self.ram.ri32(t + 0x5c).wrapping_add(1), n) } else { 1 };
        let fp = rem(s4.wrapping_add(1), self.ram.ri32(t + 0x50));
        let side = self.w4e_side(t, cam, s4, fp);
        let w = self.ram.rf32(t + 0x60) * self.ram.rf32(t + 0x64);
        let l = vscale(side, w);
        let r = vscale(side, -w);
        let p = self.w4e_point(t, s4);
        (s4, fp, side, vadd(l, p), vadd(r, p))
    }

    /// 0x1a6104: the trail as a Gouraud ribbon with a centre line (a triangle strip, PRIM bits | 0x4c, six
    /// vertices a segment, a0's upper word x 16 added to Z): from the oldest point to the newest, each segment the
    /// previous edge pair, the centre points and this edge pair (the side recomputed but for the last segment, the
    /// width growing from +0x64 x +0x60 to +0x60), the centre in colour +0x20, the edges +0x30, alpha scaled by the
    /// segment's place (0 at the tail) and the fade +0x68; each segment's first two vertices never draw.
    pub(crate) fn f_1a6104(&mut self, a0: u64, a1: u32) {
        let s0 = a1;
        let cam = vnorm(self.ram.rv4(CAMERA_DIR));
        let prim = (self.ram.r64(PRIM_BITS) | 0x4c) as u32;
        let dz = ((a0 >> 32) as u32).wrapping_shl(4) as i32;
        let (mut s4, mut fp, mut side, mut l, mut r) = self.w4e_ribbon_start(s0, cam);
        let mut hist = 0u32;
        let mut verts: Vec<Vert> = Vec::new();
        let mut s5 = 0i32;
        let mut n = self.ram.ri32(s0 + 0x54);
        while s5 < n - 1 {
            let (l0, r0) = (l, r);
            let d0 = s4;
            s4 = fp;
            let f2 = (s5 + 1) as f32 / (n - 1) as f32;
            fp = rem(s4.wrapping_add(1), self.ram.ri32(s0 + 0x50));
            if s5 < n - 2 {
                side = self.w4e_side(s0, cam, s4, fp);
            }
            let w64 = self.ram.rf32(s0 + 0x64);
            let f1 = (1.0 - w64) * f2 + w64;
            let w60 = self.ram.rf32(s0 + 0x60);
            l = vadd(vscale(side, f1 * w60), self.w4e_point(s0, s4));
            r = vadd(vscale(side, -w60 * f1), self.w4e_point(s0, s4));
            let d4 = s4;
            let colour = |m: &Self, at: u32, k: i32| {
                let mut c = m.ram.rv4(s0 + at);
                let f = k as f32 / (m.ram.ri32(s0 + 0x54) - 1) as f32;
                c[3] = f * c[3] * m.ram.rf32(s0 + 0x68);
                rgba(c)
            };
            let c90 = colour(self, 0x20, s5);
            let ca0 = colour(self, 0x20, s5 + 1);
            let cb0 = colour(self, 0x30, s5);
            let cc0 = colour(self, 0x30, s5 + 1);
            let pd0 = self.w4e_point(s0, d0);
            let pd4 = self.w4e_point(s0, d4);
            let seg = [(l0, cb0, true), (l, cc0, true), (pd0, c90, false), (pd4, ca0, false), (r0, cb0, false), (r, cc0, false)];
            for (p, c, force) in seg {
                let v = self.w4e_vertex(p, dz, &mut hist, force, c);
                verts.push(v);
            }
            s5 += 1;
            n = self.ram.ri32(s0 + 0x54);
        }
        self.w4e_draw(prim, &verts, false);
    }

    /// 0x1a6a88: the trail as a ribbon in the one colour +0x20 (a Gouraud triangle strip, PRIM bits | 0x4c, the
    /// edge pairs only, four vertices a segment with a colour before each pair): as 0x1a6104, alpha x the fade
    /// +0x68 x the segment's place; each segment's first pair never draws.
    pub(crate) fn f_1a6a88(&mut self, a0: u64, a1: u32) {
        let s2 = a1;
        let cam = vnorm(self.ram.rv4(CAMERA_DIR));
        let prim = (self.ram.r64(PRIM_BITS) | 0x4c) as u32;
        let dz = ((a0 >> 32) as u32).wrapping_shl(4) as i32;
        let (_, mut s7, mut side, mut l, mut r) = self.w4e_ribbon_start(s2, cam);
        let mut hist = 0u32;
        let mut verts: Vec<Vert> = Vec::new();
        let mut s4 = 0i32;
        let mut n = self.ram.ri32(s2 + 0x54);
        while s4 < n - 1 {
            let (l0, r0) = (l, r);
            let a2 = s7;
            let f3 = s4 as f32 / (n - 1) as f32;
            let f20 = (s4 + 1) as f32 / (n - 1) as f32;
            s7 = rem(a2.wrapping_add(1), self.ram.ri32(s2 + 0x50));
            if s4 < n - 2 {
                side = self.w4e_side(s2, cam, a2, s7);
            }
            let w64 = self.ram.rf32(s2 + 0x64);
            let f1 = (1.0 - w64) * f20 + w64;
            let w60 = self.ram.rf32(s2 + 0x60);
            l = vadd(vscale(side, f1 * w60), self.w4e_point(s2, a2));
            r = vadd(vscale(side, -w60 * f1), self.w4e_point(s2, a2));
            let colour = |m: &Self, f: f32| {
                let mut c = m.ram.rv4(s2 + 0x20);
                c[3] = m.ram.rf32(s2 + 0x68) * c[3] * f;
                rgba(c)
            };
            let cp = colour(self, f3);
            let v = self.w4e_vertex(l0, dz, &mut hist, true, cp);
            verts.push(v);
            let v = self.w4e_vertex(r0, dz, &mut hist, true, cp);
            verts.push(v);
            let cc = colour(self, f20);
            let v = self.w4e_vertex(l, dz, &mut hist, false, cc);
            verts.push(v);
            let v = self.w4e_vertex(r, dz, &mut hist, false, cc);
            verts.push(v);
            s4 += 1;
            n = self.ram.ri32(s2 + 0x54);
        }
        self.w4e_draw(prim, &verts, false);
    }

    /// The cap of a trail (0x1a7204 / 0x1a7824): the newest point projected (the centre), then `count` + 1 points
    /// of the half circle of radius +0x60 ahead of it (angles -0x4000 .. 0x4000 in steps of 0x8000 / `count`, in
    /// the plane of the motion (newest - the one before) and the side), the clip history going on from the centre.
    fn w4e_cap(&mut self, a0: u64, t: u32, count: i32, centre: u32, rim: u32) -> Vec<Vert> {
        let dz = ((a0 >> 32) as u32).wrapping_shl(4) as i32;
        let mut hist = 0u32;
        let i = self.ram.ri32(t + 0x5c);
        let m = self.m4(VIEW_PROJECTION);
        self.vu0_set_matrix(&m);
        let (mut o, flags) = self.vu0_vertex(&m, self.w4e_point(t, i));
        if flags != 0 {
            hist |= 1;
        }
        o[2] = o[2].wrapping_add(dz);
        let mut verts: Vec<Vert> = vec![(o, centre, false)];
        let prev = (if i == 0 { self.ram.ri32(t + 0x50) } else { i }) - 1;
        let cam = vnorm(self.ram.rv4(CAMERA_DIR));
        let dir = vnorm(vsub(self.w4e_point(t, i), self.w4e_point(t, prev)));
        let side = vnorm(vcross(dir, cam));
        let step = (0x8000i32.checked_div(count).unwrap_or(0)) as f32;
        let mut f20 = -16384.0f32;
        let mut k = 0;
        while k <= count {
            let (c, s) = self.w4e_cos_sin(f20);
            let w60 = self.ram.rf32(t + 0x60);
            let (x, y) = (w60 * c, w60 * s);
            f20 += step;
            let v: [f32; 4] = std::array::from_fn(|j| (dir[j] * x + side[j] * y) + cam[j] * 0.0);
            let p = vadd(v, self.w4e_point(t, self.ram.ri32(t + 0x5c)));
            let v = self.w4e_vertex(p, dz, &mut hist, false, rim);
            verts.push(v);
            k += 1;
        }
        verts
    }

    /// 0x1a7204: the cap of 0x1a6104's ribbon: a Gouraud triangle fan (PRIM bits | 0x4d), the centre in colour
    /// +0x20 and the rim +0x30 (alpha x the fade +0x68), (+0x58 + 2) x 2 segments.
    pub(crate) fn f_1a7204(&mut self, a0: u64, a1: u32) {
        let s3 = a1;
        let prim = (self.ram.r64(PRIM_BITS) | 0x4d) as u32;
        let mut c = self.ram.rv4(s3 + 0x20);
        c[3] *= self.ram.rf32(s3 + 0x68);
        let centre = rgba(c);
        let mut c = self.ram.rv4(s3 + 0x30);
        c[3] *= self.ram.rf32(s3 + 0x68);
        let rim = rgba(c);
        let count = self.ram.ri32(s3 + 0x58).wrapping_add(2).wrapping_mul(2);
        let verts = self.w4e_cap(a0, s3, count, centre, rim);
        self.w4e_draw(prim, &verts, true);
    }

    /// 0x1a7824: the cap of 0x1a6a88's ribbon: a flat triangle fan (PRIM bits | 0x45) in colour +0x20 (alpha x the
    /// fade +0x68), +0x58 + 2 segments.
    pub(crate) fn f_1a7824(&mut self, a0: u64, a1: u32) {
        let s3 = a1;
        let prim = (self.ram.r64(PRIM_BITS) | 0x45) as u32;
        let mut c = self.ram.rv4(s3 + 0x20);
        c[3] *= self.ram.rf32(s3 + 0x68);
        let colour = rgba(c);
        let count = self.ram.ri32(s3 + 0x58).wrapping_add(2);
        let verts = self.w4e_cap(a0, s3, count, colour, colour);
        self.w4e_draw(prim, &verts, true);
    }
}
