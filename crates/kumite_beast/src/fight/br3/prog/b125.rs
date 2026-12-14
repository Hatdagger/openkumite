//! The PS2 game's code at 0x125000..0x12b000, ported (engine addition): see `prog` for the conventions.
//!
//! Mostly the collision shapes: a shape group (a block from the pool: [self, prev, next, +0xc next in a hit chain,
//! .., +0x2c flags, +0x30 class mask, +0x34 shape count, +0x3c the shapes]) holds 0x40-byte shapes: +0 flags (1, 2
//! off; 4 sphere, 8 capsule, 0x10 box, 0x20 inner box; 0x3f0000 the box's open faces; 0xfc00000 the face hit),
//! +4 the matrix it follows, +8 the bone, +0xc a second matrix (the capsule's end), +0x10 the push vector out (w the
//! depth), +0x20 / +0x30 the centre or the box's two corners, +0x2c the radius. Then the survival mode's stage
//! table helpers at 0x12a218..
//!
//! State: none (the game's memory)

// the float tests keep the program's comparisons (a NaN fails them as on the EE)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use super::super::Machine;

type V4 = [f32; 4];

/// Where 0x126130 keeps the vectors it hands to the drawing functions (the program's stack frame; the port keeps
/// it at the top of the RAM, where the game's stack is).
const FRAME_126130: u32 = 0x01ff_d120;

/// The pool's header (`ram_map::POOL`).
const POOL: u32 = 0x001f_4e78;

fn add(a: V4, b: V4) -> V4 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

fn sub(a: V4, b: V4) -> V4 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

fn scale(a: V4, s: f32) -> V4 {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s]
}

/// VMUL.xyz then VADDy.x, VADDz.x: x*x' + y*y' + z*z'.
fn dot3(a: V4, b: V4) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The VU's division (by zero: the largest float, signed).
fn vu_div(a: f32, b: f32) -> f32 {
    if b == 0.0 {
        let neg = a.is_sign_negative() != b.is_sign_negative();
        if neg { -f32::MAX } else { f32::MAX }
    } else {
        a / b
    }
}

/// The EE FPU's div.s (by zero: the largest float, signed).
fn fdiv(a: f32, b: f32) -> f32 {
    vu_div(a, b)
}

/// The vector's length (VSQRT of the squared length).
fn len3(a: V4) -> f32 {
    dot3(a, a).sqrt()
}

/// The vector made unit: xyz times 1 / length, w 0 (VSQRT, VDIV, VMULq.xyz into a cleared register).
fn unit(a: V4) -> V4 {
    let q = vu_div(1.0, len3(a));
    [a[0] * q, a[1] * q, a[2] * q, 0.0]
}

/// The three rows times the vector's xyz (VMULAx, VMADDAy, VMADDz).
fn rows3(r: &[V4; 3], v: V4) -> V4 {
    let mut o = [0.0; 4];
    for i in 0..4 {
        o[i] = r[0][i] * v[0] + r[1][i] * v[1] + r[2][i] * v[2];
    }
    o
}

#[allow(clippy::too_many_arguments, clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_range_loop)]
impl Machine {
    /// The matrix at `m` (four rows) times the point (VMULAx, VMADDAy, VMADDAz, VMADDw).
    fn b125_mat4(&self, m: u32, v: V4) -> V4 {
        let r = [self.ram.rv4(m), self.ram.rv4(m + 0x10), self.ram.rv4(m + 0x20), self.ram.rv4(m + 0x30)];
        let mut o = [0.0; 4];
        for i in 0..4 {
            o[i] = r[0][i] * v[0] + r[1][i] * v[1] + r[2][i] * v[2] + r[3][i] * v[3];
        }
        o
    }

    /// The matrix at `m`'s three rows times the vector (no translation).
    fn b125_mat3(&self, m: u32, v: V4) -> V4 {
        rows3(&[self.ram.rv4(m), self.ram.rv4(m + 0x10), self.ram.rv4(m + 0x20)], v)
    }

    /// The rotation part of the rigid matrix at `m` transposed (the program's inverse with PEXTLW / PEXTUW /
    /// PCPYLD / PCPYUD: rows [m0.x m1.x m2.x 0], [m0.y ..], [m0.z ..]).
    fn b125_inv_rows(&self, m: u32) -> [V4; 3] {
        let (r0, r1, r2) = (self.ram.rv4(m), self.ram.rv4(m + 0x10), self.ram.rv4(m + 0x20));
        [[r0[0], r1[0], r2[0], 0.0], [r0[1], r1[1], r2[1], 0.0], [r0[2], r1[2], r2[2], 0.0]]
    }

    /// A shape's centre in the world: its +0x20 point (w 1) through its matrix, or the matrix's own position when
    /// flag 0x800.
    fn b125_centre(&self, s: u32) -> V4 {
        if self.ram.r32(s) & 0x800 != 0 {
            self.ram.rv4(self.ram.r32(s + 4) + 0x30)
        } else {
            let mut p = self.ram.rv4(s + 0x20);
            p[3] = 1.0;
            self.b125_mat4(self.ram.r32(s + 4), p)
        }
    }

    /// A capsule's two ends in the world (+0x20 through its matrix; +0x30 through the second matrix, or the first
    /// when there is none or flag 0x20000000; flag 0x10000000: the start end is stored into +0x30 and the end is
    /// left untransformed).
    fn b125_capsule_ends(&mut self, s: u32) -> (V4, V4) {
        let mut a = self.ram.rv4(s + 0x20);
        let mut b = self.ram.rv4(s + 0x30);
        b[3] = 1.0;
        a[3] = 1.0;
        a = self.b125_mat4(self.ram.r32(s + 4), a);
        if self.ram.r32(s) & 0x1000_0000 != 0 {
            self.ram.wv4(s + 0x30, a);
        } else {
            let m2 = self.ram.r32(s + 0xc);
            if m2 != 0 && self.ram.r32(s) & 0x2000_0000 == 0 {
                b = self.b125_mat4(m2, b);
            } else {
                b = self.b125_mat4(self.ram.r32(s + 4), b);
            }
        }
        (a, b)
    }

    /// 0x1251f0: the task whose +8 word is `a0` found in the task ring (head 0x1f4e90): its data (+0x10), or 0.
    pub(crate) fn f_1251f0(&mut self, a0: u32) -> u32 {
        let head = 0x001f_4e90;
        let mut t = self.ram.r32(head);
        if t == head {
            return 0;
        }
        loop {
            if self.ram.r32(t + 8) == a0 {
                return t + 0x10;
            }
            t = self.ram.r32(t);
            if t == head {
                return 0;
            }
        }
    }

    /// The shape group's header filled and the group linked after the list head `head` (+8 its first, +0x14 the
    /// count), its `n` shapes cleared (flags 3: off).
    fn b125_group_init(&mut self, g: u32, n: u32, head: u32, counter: u32) {
        self.ram.w32(g + 0x28, 0);
        let first = self.ram.r32(head + 8);
        self.ram.w32(first + 4, g);
        self.ram.w32(g, g);
        self.ram.w32(g + 4, head);
        self.ram.w32(g + 8, self.ram.r32(head + 8));
        self.ram.w32(head + 8, g);
        self.ram.w32(counter + 0x14, self.ram.r32(counter + 0x14).wrapping_add(1));
        for o in [0xc, 0x10, 0x14, 0x18, 0x1c, 0x2c, 0x30] {
            self.ram.w32(g + o, 0);
        }
        self.ram.w32(g + 0x34, n);
        self.ram.w32(g + 0x3c, g + 0x40);
        if (n as i32) > 0 {
            let mut i = 0i32;
            loop {
                let s = (i as u32 * 0x40).wrapping_add(self.ram.r32(g + 0x3c));
                self.ram.w32(s, 3);
                for o in (4..0x20).step_by(4) {
                    let s = (i as u32 * 0x40).wrapping_add(self.ram.r32(g + 0x3c));
                    self.ram.w32(s + o, 0);
                }
                i += 1;
                if i >= self.ram.ri32(g + 0x34) {
                    break;
                }
            }
        }
    }

    /// 0x125ba8: a shape group of `a0` shapes allocated from the pool and linked after the list head `a1`: the
    /// group, or 0.
    pub(crate) fn f_125ba8(&mut self, a0: u32, a1: u32) -> u32 {
        let g = self.f_123544(POOL, (a0 << 6).wrapping_add(0x40));
        if g == 0 {
            return 0;
        }
        self.ram.w32(g + 0x20, 0);
        self.b125_group_init(g, a0, a1, a1);
        g
    }

    /// 0x125cdc: a shape group of `a0` shapes allocated from the pool and linked after the list `a1`'s +4 node (the
    /// count still `a1`'s): the group, or 0.
    pub(crate) fn f_125cdc(&mut self, a0: u32, a1: u32) -> u32 {
        let g = self.f_123544(POOL, (a0 << 6).wrapping_add(0x40));
        if g == 0 {
            return 0;
        }
        self.ram.w32(g + 0x20, 0);
        let head = self.ram.r32(a1 + 4);
        self.b125_group_init(g, a0, head, a1);
        g
    }

    /// 0x125e14: the shape group `a0` unlinked from its list (`a1` counts one less) and given back to the pool.
    pub(crate) fn f_125e14(&mut self, a0: u32, a1: u32) {
        self.f_126100(a0, a1);
        self.f_123424(POOL, a0);
    }

    /// 0x125e60: the group's shapes switched: 0 all off (flag 1), 1 the real shapes back on (flag 1 cleared where
    /// a kind is set), 2 all reset to 3.
    pub(crate) fn f_125e60(&mut self, a0: u32, a1: u32) {
        let n = |m: &Self| m.ram.ri32(a0 + 0x34);
        let mut i = 0i32;
        match a1 {
            1 => {
                while i < n(self) {
                    let s = (i as u32 * 0x40).wrapping_add(self.ram.r32(a0 + 0x3c));
                    let f = self.ram.r32(s);
                    if f & 0x3c != 0 {
                        self.ram.w32(s, f & !1);
                    }
                    i += 1;
                }
            }
            0 => {
                while i < n(self) {
                    let s = (i as u32 * 0x40).wrapping_add(self.ram.r32(a0 + 0x3c));
                    self.ram.w32(s, self.ram.r32(s) | 1);
                    i += 1;
                }
            }
            2 => {
                while i < n(self) {
                    let s = (i as u32 * 0x40).wrapping_add(self.ram.r32(a0 + 0x3c));
                    self.ram.w32(s, 3);
                    i += 1;
                }
            }
            _ => {}
        }
    }

    /// 0x125f58: the group's shapes bound to the model `a1`'s bones: each real shape's matrix (+4) set from its bone
    /// number (+8; negative: the identity at 0x1f41c0), flag 2 set when there is none.
    pub(crate) fn f_125f58(&mut self, a0: u32, a1: u32) {
        let mut i = 0i32;
        while i < self.ram.ri32(a0 + 0x34) {
            let s = ((i as u32) << 6).wrapping_add(self.ram.r32(a0 + 0x3c));
            let f = self.ram.r32(s);
            self.ram.w32(s, f & 0xffff_fffd);
            let mut off = f & 0x3c == 0;
            if !off {
                let bone = self.ram.r32(((i as u32) << 6).wrapping_add(self.ram.r32(a0 + 0x3c)) + 8);
                let mut m = 0u32;
                if (bone as i32) < 0 {
                    m = 0x001f_41c0;
                } else {
                    let k = self.f_16e40c(a1, bone);
                    if (k as i32) >= 0 {
                        m = (k << 6).wrapping_add(self.ram.r32(a1 + 0x1c));
                    }
                }
                let e = ((i as u32) << 6).wrapping_add(self.ram.r32(a0 + 0x3c));
                self.ram.w32(e + 4, m);
                let e = ((i as u32) << 6).wrapping_add(self.ram.r32(a0 + 0x3c));
                self.ram.w32(e + 0xc, 0);
                off = m == 0;
            }
            if off {
                self.ram.w32(s, self.ram.r32(s) | 2);
            }
            i += 1;
        }
    }

    /// 0x1260b0: the (static) shape group `a0` linked after the list head `a1` and its header cleared.
    pub(crate) fn f_1260b0(&mut self, a0: u32, a1: u32) {
        if self.ram.r32(a0 + 4) != 0 {
            log::warn!(
                "br3: shape group {a0:#x} linked again (prev {:#x}, list {a1:#x})\n{}",
                self.ram.r32(a0 + 4),
                std::backtrace::Backtrace::force_capture()
            );
        }
        self.ram.w32(a0 + 0x20, 0);
        self.ram.w32(a0 + 0x28, 0);
        let first = self.ram.r32(a1 + 8);
        self.ram.w32(first + 4, a0);
        self.ram.w32(a0, a0);
        self.ram.w32(a0 + 4, a1);
        self.ram.w32(a0 + 8, self.ram.r32(a1 + 8));
        self.ram.w32(a1 + 8, a0);
        self.ram.w32(a1 + 0x14, self.ram.r32(a1 + 0x14).wrapping_add(1));
        for o in [0xc, 0x10, 0x14, 0x18, 0x1c, 0x2c, 0x30] {
            self.ram.w32(a0 + o, 0);
        }
    }

    /// 0x126100: the shape group `a0` unlinked from its list (`a1`'s count one less), when linked.
    pub(crate) fn f_126100(&mut self, a0: u32, a1: u32) {
        let prev = self.ram.r32(a0 + 4);
        if prev != 0 {
            let next = self.ram.r32(a0 + 8);
            self.ram.w32(prev + 8, next);
            self.ram.w32(next + 4, prev);
            self.ram.w32(a0 + 4, 0);
            self.ram.w32(a1 + 0x14, self.ram.r32(a1 + 0x14).wrapping_sub(1));
        }
    }

    /// 0x126130: the group's shapes drawn (the debug view): spheres as circles, capsules as a line and two circles,
    /// boxes as boxes; `a1` the drawing's context. A shape of no kind is printed.
    pub(crate) fn f_126130(&mut self, a0: u32, a1: u32) {
        // the colour word the program passes is 0x00ffffff_00000100 (64-bit): the stubs take its low word
        let col = 0x100u32;
        let fr = FRAME_126130;
        let mut s = self.ram.r32(a0 + 0x3c);
        let mut i = 0i32;
        while i < self.ram.ri32(a0 + 0x34) {
            let f = self.ram.r32(s);
            if f & 3 != 0 {
                // off
            } else if f & 4 != 0 {
                if self.ram.r32(s + 4) == 0 {
                    for o in [0, 4, 8, 0xc] {
                        self.ram.w32(fr + o, 0);
                    }
                } else {
                    self.ram.copy(fr, s + 0x20, 16);
                    self.ram.wf32(fr + 0xc, 1.0);
                    let p = self.b125_mat4(self.ram.r32(s + 4), self.ram.rv4(fr));
                    self.ram.wv4(fr, p);
                }
                let r = self.ram.rf32(s + 0x2c);
                self.f_119510(col, fr, a1, r);
            } else if self.ram.r32(s) & 8 != 0 {
                let (b1, b2) = (fr + 0x10, fr + 0x20);
                self.ram.copy(b1, s + 0x20, 16);
                self.ram.copy(b2, s + 0x30, 16);
                if self.ram.r32(s + 4) != 0 {
                    self.ram.wf32(b1 + 0xc, 1.0);
                    self.ram.wf32(b2 + 0xc, 1.0);
                    let p = self.b125_mat4(self.ram.r32(s + 4), self.ram.rv4(b1));
                    self.ram.wv4(b1, p);
                    let ff = self.ram.r32(s);
                    if ff & 0x1000_0000 == 0 {
                        let m2 = self.ram.r32(s + 0xc);
                        let m = if m2 != 0 && ff & 0x2000_0000 == 0 { m2 } else { self.ram.r32(s + 4) };
                        let p = self.b125_mat4(m, self.ram.rv4(b2));
                        self.ram.wv4(b2, p);
                    }
                }
                self.f_117290(col, b1, b2, a1);
                if 0.0 < self.ram.rf32(s + 0x2c) {
                    let r = self.ram.rf32(s + 0x2c);
                    self.f_119510(col, b1, a1, r);
                    let r = self.ram.rf32(s + 0x2c);
                    self.f_119510(col, b2, a1, r);
                }
            } else if self.ram.r32(s) & 0x10 != 0 || self.ram.r32(s) & 0x20 != 0 {
                let m = self.ram.r32(s + 4);
                let m = if m == 0 { 0x001f_41c0 } else { m };
                self.f_119278(col, m, s + 0x20, s + 0x30, a1);
            } else {
                let f = self.ram.r32(s);
                if f & 0x40 == 0 && f & 0x80 == 0 && f & 0x100 == 0 && f & 0x200 == 0 {
                    // "head %p class %x prim %d" (a0, +0x30, +0x34), "No.%d ERROR flag %x" (i, flags)
                    self.f_1ebbd8(0x001f_d940);
                    self.f_1ebbd8(0x001f_d960);
                }
            }
            i += 1;
            s = s.wrapping_add(0x40);
        }
    }

    /// 0x1264fc: every shape group of the list `a3` whose class mask meets `a0` and not `a1` (and whose +0x34 is not
    /// negative) drawn (0x126130, context `a2`), in the debug drawing's state.
    pub(crate) fn f_1264fc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        self.ram.w32(0x001f_4320, self.ram.r32(0x001f_4320) & 0xffff_fff7);
        self.ram.w64(0x001f_4e10, self.ram.r64(0x001f_4e10) | 0x200);
        self.f_111738(0, 1, 0);
        self.f_111e68(0x11, 7, 0, 0);
        self.f_11176c(0, 5);
        let mut node = self.ram.r32(a3 + 8);
        let mut guard = 0;
        while self.ram.r32(node) != 1 {
            guard += 1;
            if guard == 10000 {
                let mut n = self.ram.r32(a3 + 8);
                let mut seen = Vec::new();
                for _ in 0..12 {
                    seen.push(format!("{n:#x}[{:#x} {:#x} {:#x}]", self.ram.r32(n), self.ram.r32(n + 4), self.ram.r32(n + 8)));
                    n = self.ram.r32(n + 8);
                }
                log::warn!("br3: shape list {a3:#x} cycles: {}", seen.join(" "));
                break;
            }
            let g = self.ram.r32(node);
            let class = self.ram.r32(g + 0x30);
            if a1 & class == 0 && a0 & class != 0 {
                let n = self.ram.r32(g + 0x34);
                if n != 0 && n & 0x8000_0000 == 0 {
                    self.f_126130(g, a2);
                }
            }
            node = self.ram.r32(node + 8);
        }
        self.ram.w32(0x001f_4320, self.ram.r32(0x001f_4320) | 8);
        self.ram.w64(0x001f_4e10, self.ram.r64(0x001f_4e10) & !0x200);
    }

    /// 0x126900: the deepest hit of the hit chain from `a0` (+0xc links): its shape at 0x1f423c, its group at
    /// 0x1f4238 (0x1f423c 0 when none); the depth (-1 when none).
    pub(crate) fn f_126900(&mut self, a0: u32) -> f32 {
        let mut best = -1.0f32;
        let mut g = self.ram.r32(a0 + 0xc);
        self.ram.w32(0x001f_423c, 0);
        while g != 0 {
            let mut s = self.ram.r32(g + 0x3c);
            let mut i = 0i32;
            while i < self.ram.ri32(g + 0x34) {
                i += 1;
                if self.ram.r32(s) & 3 == 0 {
                    let d = self.ram.rf32(s + 0x1c);
                    if best < d {
                        best = d;
                        self.ram.w32(0x001f_423c, s);
                        self.ram.w32(0x001f_4238, g);
                    }
                }
                s = s.wrapping_add(0x40);
            }
            g = self.ram.r32(g + 0xc);
        }
        best
    }

    /// 0x12698c: the hit chain from `a0`'s pushes summed into 0x1f4070 (each hit's direction made unit times its
    /// depth).
    pub(crate) fn f_12698c(&mut self, a0: u32) {
        self.ram.wv4(0x001f_4070, [0.0; 4]);
        let mut g = self.ram.r32(a0 + 0xc);
        while g != 0 {
            let mut s = self.ram.r32(g + 0x3c);
            let mut i = 0i32;
            while i < self.ram.ri32(g + 0x34) {
                if self.ram.r32(s) & 3 == 0 {
                    let d = self.ram.rf32(s + 0x1c);
                    if 0.0 < d {
                        let mut u = unit(self.ram.rv4(s + 0x10));
                        u[3] = 0.0;
                        let v = scale(u, d);
                        let t = add(self.ram.rv4(0x001f_4070), v);
                        self.ram.wv4(0x001f_4070, t);
                    }
                }
                i += 1;
                s = s.wrapping_add(0x40);
            }
            g = self.ram.r32(g + 0xc);
        }
    }

    /// 0x126a7c: the point `a0` pushed out of the hit chain from `a1`'s boxes into 0x1f4070 (a box: 0x12a0a0, an
    /// inner box: 0x12a1d8, else the point copied). (The program leaves the last depth read in f0: the caller at
    /// 0x151914 stores it; the signature has no result.)
    pub(crate) fn f_126a7c(&mut self, a0: u32, a1: u32) {
        let mut g = self.ram.r32(a1 + 0xc);
        while g != 0 {
            let mut s = self.ram.r32(g + 0x3c);
            let mut i = 0i32;
            while i < self.ram.ri32(g + 0x34) {
                let f = self.ram.r32(s);
                if f & 3 == 0 && self.ram.rf32(s + 0x1c) != 0.0 {
                    if f & 0x10 != 0 {
                        self.f_12a0a0(s, a0, 0x001f_4070);
                    } else if self.ram.r32(s) & 0x20 != 0 {
                        self.f_12a1d8(s, a0, 0x001f_4070);
                    } else {
                        self.ram.copy(0x001f_4070, a0, 16);
                    }
                }
                i += 1;
                s = s.wrapping_add(0x40);
            }
            g = self.ram.r32(g + 0xc);
        }
    }

    /// 0x126b94: the hit of the chain from `a1` nearest the point `a0` (within 100000): its shape at 0x1f423c, group
    /// at 0x1f4238, index at 0x1f4228; the distance, or -1 when none.
    pub(crate) fn f_126b94(&mut self, a0: u32, a1: u32) -> f32 {
        let mut best = self.ram.rf32(0x0020_bf60);
        self.ram.w32(0x001f_423c, 0);
        self.ram.w32(0x001f_4228, 0);
        let mut g = self.ram.r32(a1 + 0xc);
        while g != 0 {
            let mut s = self.ram.r32(g + 0x3c);
            let mut i = 0u32;
            while (i as i32) < self.ram.ri32(g + 0x34) {
                let f = self.ram.r32(s);
                if f & 3 == 0 && self.ram.rf32(s + 0x1c) != 0.0 {
                    let at = if f & 0xf0 != 0 { s + 0x10 } else { self.ram.r32(s + 4) + 0x30 };
                    let d = len3(sub(self.ram.rv4(a0), self.ram.rv4(at)));
                    let dd = self.f_1ea918(d);
                    let lim = self.ram.r64(0x001f_da58);
                    if (self.f_1e9a78(dd, lim) as i32) <= 0 && d < best {
                        best = d;
                        self.ram.w32(0x001f_423c, s);
                        self.ram.w32(0x001f_4238, g);
                        self.ram.w32(0x001f_4228, i);
                    }
                }
                i += 1;
                s = s.wrapping_add(0x40);
            }
            g = self.ram.r32(g + 0xc);
        }
        let bd = self.f_1ea918(best);
        let none = self.ram.r64(0x001f_da60);
        if self.f_1e9a78(bd, none) != 0 { best } else { -1.0 }
    }

    /// 0x126d18: the floor under the point `a0` in the hit chain from `a1`: the box or inner box hit whose push
    /// target (+0x10, set here to the matrix's position plus the box's low / high corner) is highest above it
    /// (over the limit at gp-0x7f88): shape at 0x1f423c, group 0x1f4238, index 0x1f4228. The comparison of the
    /// height with the "none" value (nonzero: found); the program's f0 holds the height or -1.
    pub(crate) fn f_126d18(&mut self, a0: u32, a1: u32) -> u32 {
        let mut best = self.ram.rf32(0x0020_bf64);
        self.ram.w32(0x001f_423c, 0);
        self.ram.w32(0x001f_4228, 0);
        let mut g = self.ram.r32(a1 + 0xc);
        while g != 0 {
            let mut s = self.ram.r32(g + 0x3c);
            let mut i = 0u32;
            let lim = self.ram.rf32(0x0020_bf68);
            while (i as i32) < self.ram.ri32(g + 0x34) {
                if self.ram.r32(s) & 3 == 0 && self.ram.rf32(s + 0x1c) != 0.0 {
                    let mut hit = false;
                    if self.ram.r32(s) & 0x0400_0010 == 0x0400_0010 {
                        let v = add(self.ram.rv4(self.ram.r32(s + 4) + 0x30), self.ram.rv4(s + 0x20));
                        self.ram.wv4(s + 0x10, v);
                        hit = true;
                    } else if self.ram.r32(s) & 0x0800_0020 == 0x0800_0020 {
                        let v = add(self.ram.rv4(self.ram.r32(s + 4) + 0x30), self.ram.rv4(s + 0x30));
                        self.ram.wv4(s + 0x10, v);
                        hit = true;
                    }
                    if hit {
                        let h = self.ram.rf32(s + 0x14) - self.ram.rf32(a0 + 4);
                        if !(h <= lim) && h < best {
                            best = h;
                            self.ram.w32(0x001f_423c, s);
                            self.ram.w32(0x001f_4238, g);
                            self.ram.w32(0x001f_4228, i);
                        }
                    }
                }
                i += 1;
                s = s.wrapping_add(0x40);
            }
            g = self.ram.r32(g + 0xc);
        }
        let bd = self.f_1ea918(best);
        let none = self.ram.r64(0x001f_da68);
        self.f_1e9a78(bd, none)
    }

    /// 0x126fd8: the groups of the list `a4` (class meeting `a2`, not `a3`) hit by shape `a1` of group `a0` chained
    /// from `a4` (+0xc, the count at +0x10; the group itself only when its +0x2c has 0x40000000): the chain's first.
    pub(crate) fn f_126fd8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        self.ram.w32(a4 + 0x10, 0);
        self.ram.w32(a4 + 0xc, 0);
        if a0 == 0 {
            return 0;
        }
        let n = self.ram.ri32(a0 + 0x34);
        if n <= 0 {
            return 0;
        }
        let shape = (a1 << 6).wrapping_add(self.ram.r32(a0 + 0x3c));
        if self.ram.r32(shape) & 3 != 0 {
            return 0;
        }
        let mut node = self.ram.r32(a4 + 8);
        while self.ram.r32(node) != 1 {
            let g = self.ram.r32(node);
            let class = self.ram.r32(g + 0x30);
            if a3 & class == 0 && a2 & class != 0 {
                // the group itself only when its +0x2c allows it
                let go = g != a0 || self.ram.r32(g + 0x2c) & 0x4000_0000 != 0;
                if go {
                    self.ram.w32(g + 0xc, 0);
                }
                if go && self.f_1272b0(g, a0, shape) != 0 {
                    self.ram.w32(g + 0xc, self.ram.r32(a4 + 0xc));
                    self.ram.w32(a4 + 0xc, g);
                    self.ram.w32(a4 + 0x10, self.ram.r32(a4 + 0x10).wrapping_add(1));
                }
            }
            node = self.ram.r32(node + 8);
        }
        self.ram.r32(a4 + 0xc)
    }

    /// 0x12711c: the groups of the list `a3` (class meeting `a1`, not `a2`) hit by the shape `a0` chained from `a3`
    /// (+0xc, count +0x10): the chain's first.
    pub(crate) fn f_12711c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        self.ram.w32(a3 + 0x10, 0);
        self.ram.w32(a3 + 0xc, 0);
        if self.ram.r32(a0) & 3 != 0 {
            return 0;
        }
        let mut node = self.ram.r32(a3 + 8);
        while self.ram.r32(node) != 1 {
            let g = self.ram.r32(node);
            let class = self.ram.r32(g + 0x30);
            if a2 & class == 0 && a1 & class != 0 {
                self.ram.w32(g + 0xc, 0);
                if self.f_1272b0(g, 0, a0) != 0 {
                    self.ram.w32(g + 0xc, self.ram.r32(a3 + 0xc));
                    self.ram.w32(a3 + 0xc, g);
                    self.ram.w32(a3 + 0x10, self.ram.r32(a3 + 0x10).wrapping_add(1));
                }
            }
            node = self.ram.r32(node + 8);
        }
        self.ram.r32(a3 + 0xc)
    }

    /// 0x1272b0: the shape `a2` tested against every real shape of the group `a0` (each hit's push into the shape's
    /// +0x10, depth +0x1c): how many hit. A sphere against spheres / capsules / boxes / inner boxes, a capsule
    /// against all but inner... as the program pairs them, a box against spheres only (the push turned around).
    pub(crate) fn f_1272b0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = a1;
        let n = self.ram.ri32(a0 + 0x34);
        let mut s = self.ram.r32(a0 + 0x3c);
        if n <= 0 {
            return 0;
        }
        let mut hits = 0u32;
        let kind = self.ram.r32(a2);
        if kind & 4 != 0 {
            let mut i = 0i32;
            while i < self.ram.ri32(a0 + 0x34) {
                let f = self.ram.r32(s);
                if a2 != s && f & 3 == 0 {
                    if f & 4 != 0 {
                        self.ram.w32(s + 0x1c, 0);
                        if self.f_127580(a2, s, s + 0x10) != 0 {
                            hits += 1;
                        }
                    } else if f & 8 != 0 {
                        // The next query can miss without writing an
                        // output. Never carry a previous penetration into it.
                        self.ram.w32(s + 0x1c, 0);
                        if self.f_1283a4(s, a2, s + 0x10) != 0 {
                            hits += 1;
                            for o in [0x10, 0x14, 0x18] {
                                let v = self.ram.rf32(s + o);
                                self.ram.wf32(s + o, -v);
                            }
                        }
                    } else if f & 0x10 != 0 {
                        self.ram.w32(s + 0x1c, 0);
                        if self.f_1276cc(a2, s, s + 0x10) != 0 {
                            hits += 1;
                        }
                    } else if f & 0x20 != 0 {
                        self.ram.w32(s + 0x1c, 0);
                        if self.f_127fe0(a2, s, s + 0x10) != 0 {
                            hits += 1;
                        }
                    }
                }
                i += 1;
                s = s.wrapping_add(0x40);
            }
            hits
        } else if self.ram.r32(a2) & 8 != 0 {
            let mut i = 0i32;
            while i < self.ram.ri32(a0 + 0x34) {
                let f = self.ram.r32(s);
                if a2 != s && f & 3 == 0 {
                    let r = if f & 4 != 0 || f & 8 != 0 {
                        self.ram.w32(s + 0x1c, 0);
                        Some(self.f_1283a4(a2, s, s + 0x10))
                    } else if f & 0x10 != 0 {
                        self.ram.w32(s + 0x1c, 0);
                        Some(self.f_128b7c(a2, s, s + 0x10))
                    } else if f & 0x20 != 0 {
                        self.ram.w32(s + 0x1c, 0);
                        Some(self.f_1295b0(a2, s, s + 0x10))
                    } else {
                        None
                    };
                    if let Some(r) = r {
                        if r != 0 {
                            hits += 1;
                        }
                    }
                }
                i += 1;
                s = s.wrapping_add(0x40);
            }
            hits
        } else if self.ram.r32(a2) & 0x10 != 0 {
            let mut i = 0i32;
            while i < self.ram.ri32(a0 + 0x34) {
                let f = self.ram.r32(s);
                if a2 != s && f & 3 == 0 && f & 4 != 0 {
                    self.ram.w32(s + 0x1c, 0);
                    // The helper always takes the sphere first. The
                    // querying box receives the face bits in both orders.
                    if self.f_1276cc(s, a2, s + 0x10) != 0 {
                        for o in [0x10, 0x14, 0x18] {
                            let v = self.ram.rf32(s + o);
                            self.ram.wf32(s + o, -v);
                        }
                        hits += 1;
                    }
                }
                i += 1;
                s = s.wrapping_add(0x40);
            }
            hits
        } else {
            hits
        }
    }

    /// 0x127580: two spheres (`a0`, `a1`) tested: on a hit the push (a1 to a0) into `a2`, its w the depth; 1 on a
    /// hit.
    pub(crate) fn f_127580(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let p = self.b125_centre(a0);
        let q = self.b125_centre(a1);
        let reach = self.ram.rf32(a0 + 0x2c) + self.ram.rf32(a1 + 0x2c);
        self.ram.wv4(a2, sub(p, q));
        let d = len3(self.ram.rv4(a2));
        if reach < d {
            return 0;
        }
        self.ram.wf32(a2 + 0xc, reach - d);
        1
    }

    /// 0x1276cc: the sphere `a0` tested against the box `a1` (its corners +0x20 / +0x30 in its matrix's space, open
    /// faces in flags 0x3f0000; flag 0x400 on the sphere: only the centre inside counts): on a hit the push out
    /// into `a2` (in the world), its w the depth, and the face hit into the box's flags; 1 on a hit.
    pub(crate) fn f_1276cc(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let r = self.ram.rf32(a0 + 0x2c);
        let mut t8 = 0u32;
        let mut a3 = self.ram.r32(a1);
        let mut p = self.b125_centre(a0);
        let m = self.ram.r32(a1 + 4);
        if m != 0 {
            p = sub(p, self.ram.rv4(m + 0x30));
            let inv = self.b125_inv_rows(m);
            p = rows3(&inv, p);
        }
        let bf = |me: &Self, o: u32| me.ram.rf32(a1 + o);
        let mut n: u32;
        let mut c: V4 = [0.0; 4];
        let mut f2 = 0.0f32;
        if self.ram.r32(a0) & 0x400 != 0 {
            if a3 & 0x10_0000 != 0 && p[1] < bf(self, 0x24) {
                return 0;
            }
            if a3 & 0x20_0000 != 0 && bf(self, 0x34) < p[1] {
                return 0;
            }
            if a3 & 0x1_0000 != 0 && p[2] < bf(self, 0x28) {
                return 0;
            }
            if a3 & 0x4_0000 != 0 && bf(self, 0x38) < p[2] {
                return 0;
            }
            if a3 & 0x2_0000 != 0 && p[0] < bf(self, 0x20) {
                return 0;
            }
            if a3 & 0x8_0000 != 0 && bf(self, 0x30) < p[0] {
                return 0;
            }
            n = 3;
        } else {
            n = 0;
            let mut q = p;
            // x
            let mut done = false;
            if a3 & 0x2_0000 != 0 {
                if p[0] <= bf(self, 0x20) - r {
                    return 0;
                }
                if p[0] < bf(self, 0x20) {
                    c[0] = bf(self, 0x20);
                    if bf(self, 0x24) != bf(self, 0x34) && bf(self, 0x28) != bf(self, 0x38) {
                        t8 |= 0x80_0000;
                    }
                    done = true;
                }
            }
            if !done {
                if a3 & 0x8_0000 != 0 {
                    if bf(self, 0x30) + r <= p[0] {
                        return 0;
                    }
                    if bf(self, 0x30) < p[0] {
                        c[0] = bf(self, 0x30);
                        if bf(self, 0x24) != bf(self, 0x34) && bf(self, 0x28) != bf(self, 0x38) {
                            t8 |= 0x200_0000;
                        }
                        done = true;
                    }
                }
                if !done {
                    c[0] = 0.0;
                    q[0] = 0.0;
                    n += 1;
                }
            }
            // y
            let mut done = false;
            if a3 & 0x10_0000 != 0 {
                if p[1] <= bf(self, 0x24) - r {
                    return 0;
                }
                if p[1] < bf(self, 0x24) {
                    c[1] = bf(self, 0x24);
                    if bf(self, 0x20) != bf(self, 0x30) && bf(self, 0x28) != bf(self, 0x38) {
                        t8 |= 0x400_0000;
                    }
                    done = true;
                }
            }
            if !done {
                if a3 & 0x20_0000 != 0 {
                    if bf(self, 0x34) + r <= p[1] {
                        return 0;
                    }
                    if bf(self, 0x34) < p[1] {
                        c[1] = bf(self, 0x34);
                        if bf(self, 0x20) != bf(self, 0x30) && bf(self, 0x28) != bf(self, 0x38) {
                            t8 |= 0x800_0000;
                        }
                        done = true;
                    }
                }
                if !done {
                    c[1] = 0.0;
                    q[1] = 0.0;
                    n += 1;
                }
            }
            // z (the low side has no far-out test in the program)
            let mut done = false;
            if a3 & 0x1_0000 != 0 && p[2] < bf(self, 0x28) {
                c[2] = bf(self, 0x28);
                if bf(self, 0x20) != bf(self, 0x30) && bf(self, 0x24) != bf(self, 0x34) {
                    t8 |= 0x40_0000;
                }
                done = true;
            }
            if !done {
                if a3 & 0x4_0000 != 0 {
                    if bf(self, 0x38) + r <= p[2] {
                        return 0;
                    }
                    if bf(self, 0x38) < p[2] {
                        c[2] = bf(self, 0x38);
                        if bf(self, 0x20) != bf(self, 0x30) && bf(self, 0x24) != bf(self, 0x34) {
                            t8 |= 0x100_0000;
                        }
                        done = true;
                    }
                }
                if !done {
                    c[2] = 0.0;
                    q[2] = 0.0;
                    n += 1;
                }
            }
            c = sub(q, c);
            f2 = len3(c);
            if r <= f2 {
                return 0;
            }
        }
        let mut f3 = self.ram.rf32(0x0020_c53c);
        if n < 3 {
            a3 &= 0x3f_0000;
            t8 ^= a3 << 6;
            p = unit(c);
            f3 = f2;
        } else {
            let lo = sub(self.ram.rv4(a1 + 0x20), p);
            let hi = sub(p, self.ram.rv4(a1 + 0x30));
            let x_flat = bf(self, 0x20) == bf(self, 0x30);
            let y_flat = bf(self, 0x24) == bf(self, 0x34);
            let z_flat = bf(self, 0x28) == bf(self, 0x38);
            if !x_flat {
                if !z_flat {
                    if a3 & 0x10_0000 != 0 {
                        f3 = lo[1];
                        t8 = 0x400_0000;
                    }
                    if a3 & 0x20_0000 != 0 && hi[1] < f3 {
                        f3 = hi[1];
                        t8 = 0x800_0000;
                    }
                }
                if !y_flat {
                    if a3 & 0x1_0000 != 0 && lo[2] < f3 {
                        f3 = lo[2];
                        t8 = 0x40_0000;
                    }
                    if a3 & 0x4_0000 != 0 && hi[2] < f3 {
                        f3 = hi[2];
                        t8 = 0x100_0000;
                    }
                }
            }
            if !y_flat && !z_flat {
                if a3 & 0x2_0000 != 0 && lo[0] < f3 {
                    f3 = lo[0];
                    t8 = 0x80_0000;
                }
                if a3 & 0x8_0000 != 0 && hi[0] < f3 {
                    f3 = hi[0];
                    t8 = 0x200_0000;
                }
            }
            match t8 {
                0x100_0000 => p = [0.0, 0.0, 1.0, 1.0],
                0x40_0000 => p = [0.0, 0.0, -1.0, 1.0],
                0x80_0000 => p = [-1.0, 0.0, 0.0, 1.0],
                0x200_0000 => p = [1.0, 0.0, 0.0, 1.0],
                0x400_0000 => p = [0.0, -1.0, 0.0, 1.0],
                0x800_0000 => p = [0.0, 1.0, 0.0, 1.0],
                _ => {}
            }
        }
        self.ram.w32(a1, t8 | (self.ram.r32(a1) & 0xf03f_ffff));
        let m = self.ram.r32(a1 + 4);
        let out = if m != 0 { self.b125_mat3(m, p) } else { p };
        self.ram.wv4(a2, out);
        self.ram.wf32(a2 + 0xc, r - f3);
        1
    }

    /// 0x127fe0: the sphere `a0` tested against the inner box `a1` (it must stay inside; open faces in flags
    /// 0x3f0000): when nearer a face than its radius, the push back in into `a2` (world), w the depth, the face
    /// into the box's flags; 1 then.
    pub(crate) fn f_127fe0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let r = self.ram.rf32(a0 + 0x2c);
        let a3 = self.ram.r32(a1);
        let mut p = self.b125_centre(a0);
        let m = self.ram.r32(a1 + 4);
        if m != 0 {
            p = sub(p, self.ram.rv4(m + 0x30));
            let inv = self.b125_inv_rows(m);
            p = rows3(&inv, p);
        }
        let bf = |me: &Self, o: u32| me.ram.rf32(a1 + o);
        let mut f2 = self.ram.rf32(0x0020_c540);
        let mut t = 0u32;
        if a3 & 0x10_0000 != 0 {
            f2 = p[1] - bf(self, 0x24);
            t = 0x400_0000;
        }
        let tries: [(u32, f32, u32); 5] = [
            (0x20_0000, bf(self, 0x34) - p[1], 0x800_0000),
            (0x1_0000, p[2] - bf(self, 0x28), 0x40_0000),
            (0x4_0000, bf(self, 0x38) - p[2], 0x100_0000),
            (0x2_0000, p[0] - bf(self, 0x20), 0x80_0000),
            (0x8_0000, bf(self, 0x30) - p[0], 0x200_0000),
        ];
        for (bit, d, face) in tries {
            if a3 & bit != 0 && d < f2 {
                f2 = d;
                t = face;
            }
        }
        if r <= f2 {
            return 0;
        }
        self.ram.w32(a1, (self.ram.r32(a1) & 0xf03f_ffff) | t);
        match t {
            0x100_0000 => p = [0.0, 0.0, -1.0, 1.0],
            0x40_0000 => p = [0.0, 0.0, 1.0, 1.0],
            0x80_0000 => p = [1.0, 0.0, 0.0, 1.0],
            0x200_0000 => p = [-1.0, 0.0, 0.0, 1.0],
            0x400_0000 => p = [0.0, 1.0, 0.0, 1.0],
            0x800_0000 => p = [0.0, -1.0, 0.0, 1.0],
            _ => {}
        }
        let m = self.ram.r32(a1 + 4);
        let out = if m != 0 { self.b125_mat3(m, p) } else { p };
        self.ram.wv4(a2, out);
        self.ram.wf32(a2 + 0xc, r - f2);
        1
    }

    /// 0x1283a4: the capsule `a0` tested against the sphere (or capsule's centre) `a1`: the nearest point of the
    /// segment to the centre; on a hit the push (segment to centre, turned) into `a2`, w the depth; 1 on a hit.
    pub(crate) fn f_1283a4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let reach = self.ram.rf32(a0 + 0x2c) + self.ram.rf32(a1 + 0x2c);
        let (s, mut e) = self.b125_capsule_ends(a0);
        let c = self.b125_centre(a1);
        let mut d = sub(c, e);
        let mut l = len3(d);
        if !(l <= reach) {
            e = sub(e, s);
            d = sub(c, s);
            l = len3(d);
            if !(l <= reach) {
                if e[0] == 0.0 && e[1] == 0.0 && e[2] == 0.0 {
                    return 0;
                }
                let de = dot3(d, e);
                let ee = dot3(e, e);
                if !(0.0 < de) {
                    return 0;
                }
                if !(de < ee) {
                    return 0;
                }
                let t = fdiv(de, ee);
                let near = add(scale(e, t), s);
                self.ram.wv4(a2, sub(near, c));
                let l = len3(self.ram.rv4(a2));
                if reach < l {
                    return 0;
                }
                self.ram.wf32(a2 + 0xc, reach - l);
                return 1;
            }
        }
        self.ram.wv4(a2, scale(d, -1.0));
        self.ram.wf32(a2 + 0xc, reach - l);
        1
    }

    /// The segment's crossing of a face of the box: `t` along axis `k` at the face value `b`, the other two axes'
    /// values (u, v axes in order).
    fn b125_cross(s: V4, e: V4, k: usize, b: f32, u: usize) -> f32 {
        fdiv(b - s[k], e[k] - s[k]) * (e[u] - s[u]) + s[u]
    }

    /// 0x128b7c: the capsule `a0` (its segment) tested against the box `a1`: the faces the segment crosses (open
    /// ones in the box's flags 0x3f0000) give the contact point into `a2` (world), w 1, the faces into the box's
    /// flags; 1 on a hit. (The program's result: 0 / 1.)
    pub(crate) fn f_128b7c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let mut s3 = 0u32;
        let mut cnt = [0u32; 6];
        let mut a1hit = false;
        let (mut s, mut e) = self.b125_capsule_ends(a0);
        let m = self.ram.r32(a1 + 4);
        if m != 0 {
            let t = self.ram.rv4(m + 0x30);
            s = sub(s, t);
            e = sub(e, t);
            let inv = self.b125_inv_rows(m);
            s = rows3(&inv, s);
            e = rows3(&inv, e);
        }
        let bf = |me: &Self, o: u32| me.ram.rf32(a1 + o);
        let r = self.ram.rf32(a0 + 0x2c);
        if r != 0.0 {
            // (the z tests compare the start's x: as the program does)
            let tests: [(f32, f32, u32, bool); 6] = [
                (s[0], e[0], 0x20, true),
                (s[0], e[0], 0x30, false),
                (s[1], e[1], 0x24, true),
                (s[1], e[1], 0x34, false),
                (s[0], e[2], 0x28, true),
                (s[0], e[2], 0x38, false),
            ];
            for (k, (a, b, o, low)) in tests.into_iter().enumerate() {
                let f = bf(self, o);
                if low {
                    cnt[k] += (a <= f) as u32;
                    cnt[k] += (b <= f) as u32;
                } else {
                    cnt[k] += (f <= a) as u32;
                    cnt[k] += (f <= b) as u32;
                }
                if cnt[k] == 2 {
                    return 0;
                }
            }
        }
        let v1 = self.ram.r32(a1);
        // y faces: x and z at the crossing
        for (bit, o, ck, face) in [(0x10_0000u32, 0x24u32, 2usize, 0x400_0000u32), (0x20_0000, 0x34, 3, 0x800_0000)] {
            if v1 & bit != 0 {
                let b = bf(self, o);
                let x = Self::b125_cross(s, e, 1, b, 0);
                let z = Self::b125_cross(s, e, 1, b, 2);
                if bf(self, 0x20) <= x && x <= bf(self, 0x30) && bf(self, 0x28) <= z && z <= bf(self, 0x38) {
                    if self.ram.rf32(a0 + 0x2c) == 0.0 || cnt[ck] != 0 {
                        s3 |= face;
                        self.ram.wf32(a2, x);
                        self.ram.wf32(a2 + 4, bf(self, o));
                        self.ram.wf32(a2 + 8, z);
                    } else {
                        a1hit = true;
                    }
                }
            }
        }
        // z faces: x and y
        for (bit, o, ck, face) in [(0x1_0000u32, 0x28u32, 4usize, 0x40_0000u32), (0x4_0000, 0x38, 5, 0x100_0000)] {
            if v1 & bit != 0 {
                let b = bf(self, o);
                let x = Self::b125_cross(s, e, 2, b, 0);
                let y = Self::b125_cross(s, e, 2, b, 1);
                if bf(self, 0x20) <= x && x <= bf(self, 0x30) && bf(self, 0x24) <= y && y <= bf(self, 0x34) {
                    if self.ram.rf32(a0 + 0x2c) == 0.0 || cnt[ck] != 0 {
                        s3 |= face;
                        self.ram.wf32(a2, x);
                        self.ram.wf32(a2 + 4, y);
                        self.ram.wf32(a2 + 8, bf(self, o));
                    } else {
                        a1hit = true;
                    }
                }
            }
        }
        // x faces: y and z
        for (bit, o, ck, face) in [(0x2_0000u32, 0x20u32, 0usize, 0x80_0000u32), (0x8_0000, 0x30, 1, 0x200_0000)] {
            if v1 & bit != 0 {
                let b = bf(self, o);
                let y = Self::b125_cross(s, e, 0, b, 1);
                let z = Self::b125_cross(s, e, 0, b, 2);
                if bf(self, 0x24) <= y && y <= bf(self, 0x34) && bf(self, 0x28) <= z && z <= bf(self, 0x38) {
                    if self.ram.rf32(a0 + 0x2c) == 0.0 || cnt[ck] != 0 {
                        s3 |= face;
                        self.ram.wf32(a2, bf(self, o));
                        self.ram.wf32(a2 + 4, y);
                        self.ram.wf32(a2 + 8, z);
                    } else {
                        a1hit = true;
                    }
                }
            }
        }
        if self.ram.rf32(a0 + 0x2c) == 0.0 {
            if s3 == 0 {
                return 0;
            }
        } else if s3 == 0 && !a1hit {
            return 0;
        }
        self.b125_contact_out(a1, a2, s3);
        1
    }

    /// The contact point at `a2` taken to the world through the box `a1`'s matrix, the faces `faces` into its flags,
    /// w 1.
    fn b125_contact_out(&mut self, a1: u32, a2: u32, faces: u32) {
        let m = self.ram.r32(a1 + 4);
        if m != 0 {
            let v = self.b125_mat3(m, self.ram.rv4(a2));
            self.ram.wv4(a2, v);
            let v = add(self.ram.rv4(a2), self.ram.rv4(self.ram.r32(a1 + 4) + 0x30));
            self.ram.wv4(a2, v);
        }
        self.ram.w32(a1, (self.ram.r32(a1) & 0xf03f_ffff) | faces);
        self.ram.wf32(a2 + 0xc, 1.0);
    }

    /// 0x1295b0: the capsule `a0` (its segment) tested against the inner box `a1`: the faces the segment crosses
    /// from inside give the contact into `a2` (world), w 1, the faces into the box's flags; 1 on a hit.
    pub(crate) fn f_1295b0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let mut t8 = 0u32;
        let mut t9 = false;
        let (mut s, mut e) = self.b125_capsule_ends(a0);
        let m = self.ram.r32(a1 + 4);
        if m != 0 {
            let t = self.ram.rv4(m + 0x30);
            s = sub(s, t);
            e = sub(e, t);
            let inv = self.b125_inv_rows(m);
            s = rows3(&inv, s);
            e = rows3(&inv, e);
        }
        let bf = |me: &Self, o: u32| me.ram.rf32(a1 + o);
        let a3 = self.ram.r32(a1);
        // (open-face bit, axis, face offset, low side, face hit)
        let faces: [(u32, usize, u32, bool, u32); 6] = [
            (0x10_0000, 1, 0x24, true, 0x400_0000),
            (0x20_0000, 1, 0x34, false, 0x800_0000),
            (0x1_0000, 2, 0x28, true, 0x40_0000),
            (0x4_0000, 2, 0x38, false, 0x100_0000),
            (0x2_0000, 0, 0x20, true, 0x80_0000),
            (0x8_0000, 0, 0x30, false, 0x200_0000),
        ];
        for (bit, k, o, low, face) in faces {
            if a3 & bit == 0 {
                continue;
            }
            if self.ram.rf32(a0 + 0x2c) != 0.0 {
                let b = bf(self, o);
                let n = if low { (b <= s[k]) as u32 + (b <= e[k]) as u32 } else { (s[k] <= b) as u32 + (e[k] <= b) as u32 };
                if n == 0 {
                    t9 = true;
                    continue;
                }
                if n == 2 {
                    continue;
                }
            }
            let b = bf(self, o);
            // the other two axes in order
            let (u, w) = match k {
                0 => (1, 2),
                1 => (0, 2),
                _ => (0, 1),
            };
            let cu = Self::b125_cross(s, e, k, b, u);
            let cw = Self::b125_cross(s, e, k, b, w);
            let lo = |me: &Self, ax: usize| bf(me, 0x20 + 4 * ax as u32);
            let hi = |me: &Self, ax: usize| bf(me, 0x30 + 4 * ax as u32);
            if lo(self, u) <= cu && cu <= hi(self, u) && lo(self, w) <= cw && cw <= hi(self, w) {
                t8 |= face;
                let mut out = [0.0f32; 3];
                out[u] = cu;
                out[w] = cw;
                out[k] = b;
                self.ram.wf32(a2, out[0]);
                self.ram.wf32(a2 + 4, out[1]);
                self.ram.wf32(a2 + 8, out[2]);
            }
        }
        if self.ram.rf32(a0 + 0x2c) != 0.0 && t8 == 0 && !t9 {
            return 0;
        }
        self.b125_contact_out(a1, a2, t8);
        1
    }

    /// 0x12a0a0: the point `a1` pushed onto the face of the box `a0` it hit (flags exactly one face bit: that axis
    /// set to the face's value, w 1), then taken through the box's matrix, into `a2`.
    pub(crate) fn f_12a0a0(&mut self, a0: u32, a1: u32, a2: u32) {
        let f = self.ram.r32(a0);
        let set = |me: &mut Self, x: u32, y: u32, z: u32| {
            let v = me.ram.r32(x);
            me.ram.w32(a2, v);
            let v = me.ram.r32(y);
            me.ram.w32(a2 + 4, v);
            let v = me.ram.r32(z);
            me.ram.w32(a2 + 8, v);
            me.ram.wf32(a2 + 0xc, 1.0);
        };
        match f {
            0x100_0000 => set(self, a1, a1 + 4, a0 + 0x38),
            0x40_0000 => set(self, a1, a1 + 4, a0 + 0x28),
            0x80_0000 => set(self, a0 + 0x20, a1 + 4, a1 + 8),
            0x400_0000 => set(self, a1, a0 + 0x24, a1 + 8),
            0x200_0000 => set(self, a0 + 0x30, a1 + 4, a1 + 8),
            0x800_0000 => set(self, a1, a0 + 0x34, a1 + 8),
            _ => {}
        }
        let m = self.ram.r32(a0 + 4);
        if m != 0 {
            let v = self.b125_mat4(m, self.ram.rv4(a2));
            self.ram.wv4(a2, v);
        }
    }

    /// 0x12a1d8: the inner box's push onto its face: 0x12a0a0 (the program passes its three arguments through; the
    /// generated signature had none).
    pub(crate) fn f_12a1d8(&mut self, a0: u32, a1: u32, a2: u32) {
        self.f_12a0a0(a0, a1, a2);
    }

    /// 0x12a218: the `a1` halfwords at `a0` shuffled (each swapped with a random one after it).
    pub(crate) fn f_12a218(&mut self, a0: u32, a1: u32) {
        let n = a1 as i32;
        let last = n.wrapping_sub(1);
        let mut i = 0i32;
        while i < last {
            let r = (self.f_1ebc38() as i32) >> 16;
            let d = n.wrapping_sub(i);
            let k = if d == 0 { 0 } else { r.wrapping_rem(d) };
            let pa = a0.wrapping_add((i as u32) << 1);
            let keep = self.ram.r16(pa);
            let pb = a0.wrapping_add((i.wrapping_add(k) as u32) << 1);
            self.ram.w16(pa, self.ram.r16(pb));
            i += 1;
            self.ram.w16(pb, keep);
        }
    }

    /// 0x12a538: the survival / stage table's current entry chosen from the round number (0x1f52ba modulo the
    /// entries, one more outside survival mode): its pointer at 0x1f52d0, its +4 / +6 halfwords into 0x1f52b8 /
    /// 0x1f52ae, 0x1f52b0 cleared.
    pub(crate) fn f_12a538(&mut self) {
        let b = 0x001f_5288u32;
        let n = if self.ram.ri16(b + 0xc) == 5 { self.ram.ri16(b + 0x2e) as i32 } else { (self.ram.ri16(b + 0x2e) as i32).wrapping_add(1) };
        let k = self.ram.ri16(b + 0x32) as i32;
        let rem = if n == 0 { 0 } else { k.wrapping_rem(n) };
        let e = b.wrapping_add((rem.wrapping_mul(0xc) as u32).wrapping_add(0x4c));
        self.ram.w32(b + 0x48, e);
        self.ram.w16(b + 0x30, self.ram.r16(e + 4));
        self.ram.w16(b + 0x26, self.ram.r16(e + 6));
        self.ram.w16(b + 0x28, 0);
    }

    /// 0x12a59c: on to the next round's table entry (survival: below round 1000, the table reshuffled when the
    /// entry asks; else the special entries of round 3 and the last as the players' records allow); when the entry
    /// has flag 4 instead, 0x1f52cc gets 4. (The program returns 1 then, else 0: the signature has no result.)
    pub(crate) fn f_12a59c(&mut self, a0: u32) {
        let s0 = 0x001f_5288u32;
        let finish = |me: &mut Self| {
            me.ram.w32(s0 + 0x44, me.ram.r32(s0 + 0x44) | 4);
        };
        let next = |me: &mut Self| {
            me.ram.w16(s0 + 0x32, me.ram.r16(s0 + 0x32).wrapping_add(1));
            me.f_12a538();
        };
        let _ = a0;
        if self.ram.ri16(s0 + 0xc) == 5 {
            if self.ram.ri16(s0 + 0x32) >= 0x3e8 {
                finish(self);
                return;
            }
            if self.ram.r32(self.ram.r32(s0 + 0x48)) & 2 != 0 {
                self.f_12a218(0x001f_5150, 7);
                self.f_12a218(0x001f_5170, 0xb);
                let mut i = 0i32;
                while i < (self.ram.ri16(s0 + 0x2e) as i32) - 1 {
                    let e = (i.wrapping_mul(0xc) as u32).wrapping_add(s0);
                    if i == (self.ram.ri16(s0 + 0x2e) as i32) - 2 {
                        self.ram.w16(e + 0x50, 8);
                    } else {
                        let v = self.ram.r16(0x001f_5150 + ((i as u32) << 1));
                        self.ram.w16(e + 0x50, v);
                    }
                    let e = (i.wrapping_mul(0xc) as u32).wrapping_add(s0);
                    let v = self.ram.r16(0x001f_5170 + ((i as u32) << 1));
                    self.ram.w16(e + 0x52, v);
                    self.ram.w16(e + 0x54, 0xf0);
                    i += 1;
                }
                let last = ((self.ram.ri16(s0 + 0x2e) as i32) - 1).wrapping_mul(0xc) as u32;
                self.ram.w16(last.wrapping_add(s0) + 0x54, 0xf0);
            }
            next(self);
            return;
        }
        if self.ram.ri16(s0 + 0x32) == 3 {
            if self.ram.ri16(s0 + 0x112) == 2 && self.ram.ri32(s0 + 0x154) >= 4 && self.ram.ri16(s0 + 0x11c) == 1 {
                self.ram.w16(s0 + 0x82, 0xd);
                let e = ((self.ram.ri16(s0 + 0x32) as i32 + 1).wrapping_mul(0xc) as u32).wrapping_add(s0);
                self.ram.w16(e + 0x54, self.ram.r16(e + 0x54).wrapping_add(0x10));
            }
            if self.ram.ri16(s0 + 0x16a) == 2 && self.ram.ri32(s0 + 0x1ac) >= 4 && self.ram.ri16(s0 + 0x174) == 1 {
                let e = ((self.ram.ri16(s0 + 0x32) as i32 + 1).wrapping_mul(0xc) as u32).wrapping_add(s0);
                self.ram.w16(e + 0x52, 0xd);
                let k = (self.ram.ri16(s0 + 0x32) as i32).wrapping_mul(0xc).wrapping_add(0xc) as u32;
                let e = s0.wrapping_add(k);
                self.ram.w16(e + 0x54, self.ram.r16(e + 0x54).wrapping_add(0x10));
            }
        }
        let n = self.ram.ri16(s0 + 0x2e) as i32;
        if self.ram.ri16(s0 + 0x32) as i32 == n - 1 {
            if self.ram.ri16(s0 + 0x112) == 2 && self.ram.ri32(s0 + 0x14c) >= n && self.ram.ri16(s0 + 0x11c) == 1 {
                let p = self.ram.r32(s0 + 0x48);
                self.ram.w32(p, self.ram.r32(p) & 0xffff_fffb);
            }
            if self.ram.ri16(s0 + 0x16a) == 2 && self.ram.ri32(s0 + 0x1a4) >= self.ram.ri16(s0 + 0x2e) as i32 && self.ram.ri16(s0 + 0x174) == 1 {
                let p = self.ram.r32(s0 + 0x48);
                self.ram.w32(p, self.ram.r32(p) & 0xffff_fffb);
            }
        }
        if self.ram.r32(self.ram.r32(s0 + 0x48)) & 4 != 0 {
            finish(self);
            return;
        }
        next(self);
    }

    /// 0x12a8ac: the stage's gauge level (0x1f52be, 0..0xff) brought toward the current table entry's (+8):
    /// survival: the round times 12; else raised to it (or, kept / after `a1`, its low byte kept at least the entry
    /// less 50), never above the entry plus 31.
    pub(crate) fn f_12a8ac(&mut self, a0: u32, a1: u32) {
        let _ = a0;
        let b = 0x001f_5288u32;
        let lv = b + 0x36;
        if self.ram.ri16(b + 0xc) == 5 {
            let v = (self.ram.ri16(b + 0x32) as i32).wrapping_mul(0xc);
            self.ram.w16(lv, v as u16);
        } else {
            let a2 = self.ram.ri16(self.ram.r32(b + 0x48) + 8) as i32;
            if self.ram.r16(lv) & 0x100 != 0 || a1 != 0 {
                let low = self.ram.r8(lv) as i32;
                self.ram.w16(lv, low as u16);
                let floor = a2 - 0x32;
                if low < floor {
                    self.ram.w16(lv, floor as u16);
                }
            } else if (self.ram.ri16(lv) as i32) < a2 {
                self.ram.w16(lv, a2 as u16);
            }
            let v0 = self.ram.ri16(lv) as i32;
            let top = a2 + 0x1f;
            if top < v0 {
                self.ram.w16(lv, top as u16);
            }
        }
        if self.ram.ri16(lv) < 0 {
            self.ram.w16(lv, 0);
        }
        if self.ram.ri16(lv) >= 0x100 {
            self.ram.w16(lv, 0xff);
        }
    }

    /// 0x12a95c: the stage's gauge level (0x1f52be) moved by `a0`, kept in 0..0xff; with `a1` its 0x100 flag set.
    pub(crate) fn f_12a95c(&mut self, a0: u32, a1: u32) {
        let lv = 0x001f_52beu32;
        let v = (self.ram.ri16(lv) as i32).wrapping_add(a0 as i32);
        if v < 0 {
            self.ram.w16(lv, 0);
        } else if v < 0x100 {
            self.ram.w16(lv, v as u16);
        } else {
            self.ram.w16(lv, 0xff);
        }
        if a1 != 0 {
            self.ram.w16(lv, self.ram.r16(lv) | 0x100);
        }
    }
}

#[cfg(test)]
mod collision_tests {
    use super::*;
    use crate::fight::br3::GameFiles;

    struct NoFiles;
    impl GameFiles for NoFiles {
        fn read(&self, _: &str) -> Option<Vec<u8>> {
            None
        }
    }

    const GROUP: u32 = 0x1000;
    const SHAPE: u32 = 0x2000;
    const BALL: u32 = 0x3000;
    const TRANSFORM: u32 = 0x4000;

    fn pair(kind: u32, x: f32) -> Machine {
        let mut m = Machine::with_ram(Default::default(), Box::new(NoFiles));
        m.ram.w32(GROUP + 0x34, 1);
        m.ram.w32(GROUP + 0x3c, SHAPE);
        m.ram.w32(SHAPE, kind);
        m.ram.w32(SHAPE + 4, TRANSFORM);
        m.ram.w32(BALL, 4);
        m.ram.w32(BALL + 4, TRANSFORM);
        for i in 0..4 {
            m.ram.wf32(TRANSFORM + 20 * i, 1.);
        }
        m.ram.wv4(BALL + 0x20, [x, 0., 0., 0.5]);
        m
    }

    #[test]
    fn missed_capsule_does_not_reuse_previous_depth() {
        let mut m = pair(8, 0.25);
        m.ram.wv4(SHAPE + 0x20, [0., -1., 0., 0.25]);
        m.ram.wv4(SHAPE + 0x30, [0., 1., 0., 1.]);
        assert_eq!(m.f_1272b0(GROUP, 0, BALL), 1);
        assert_eq!(m.ram.rf32(SHAPE + 0x1c), 0.5);
        m.ram.wv4(BALL + 0x20, [2., 3., 0., 0.5]);
        assert_eq!(m.f_1272b0(GROUP, 0, BALL), 0);
        assert_eq!(m.ram.rf32(SHAPE + 0x1c), 0.);
    }

    #[test]
    fn box_and_sphere_agree_in_either_order() {
        let mut m = pair(0x3f_0010, 1.25);
        m.ram.wv4(SHAPE + 0x20, [-1., -1., -1., 0.]);
        m.ram.wv4(SHAPE + 0x30, [1., 1., 1., 0.]);
        assert_eq!(m.f_1272b0(GROUP, 0, BALL), 1);
        let push = m.ram.rv4(SHAPE + 0x10);
        m.ram.w32(GROUP + 0x3c, BALL);
        assert_eq!(m.f_1272b0(GROUP, 0, SHAPE), 1);
        assert_eq!(m.ram.rv4(BALL + 0x10), [-push[0], -push[1], -push[2], push[3]]);
        m.ram.wf32(BALL + 0x20, 2.);
        assert_eq!(m.f_1272b0(GROUP, 0, SHAPE), 0);
        assert_eq!(m.ram.rf32(BALL + 0x1c), 0.);
    }
}
