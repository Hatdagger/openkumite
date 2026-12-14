//! The PS2 game's code ported by address (engine addition, `prog`): the model parts' camera visibility test.
//!
//! 0x106dc8 (op 10.13 modes 0 / 1 through 0x1707bc) marks the parts of a model that are off the screen or nearer than
//! the frame's reference depth: flag 0x20, and flag 4 (not drawn) in mode 1. The tests run on VU0 microprograms
//! (0xd3: a point through view x projection x matrix, divided by its w, tested against the window 0x1f3e90 and for
//! z > 0, its 12.4 fixed point form in vf31; 0xe0: the window's set up); they are ported here as their arithmetic:
//! a point passes when 4096 - wx < X < wx, 4096 - wy < Y < wy and Z > 0 (X, Y, Z the projected coordinates). The
//! frame's reference depth (0x20e4c0, 12.4 fixed point) is 0x106c28's, run by op 19.0b after the camera is set.
//!
//! State: none (the game's memory)

use super::super::Machine;
use super::ps2_div;

/// The window the parts' points are tested against (x, y the upper bounds, the lower ones 4096 minus them) and the
/// count of corners off it that hides a part (+8, at most 8).
const WINDOW: u32 = 0x001f_3e90;
/// The reference point's screen position (12.4 fixed point; +8 its depth), 0x106c28's.
const REFERENCE: u32 = 0x0020_e4c0;
/// The last tested part's centre on the screen (12.4 fixed point; +8 its depth).
const CENTRE: u32 = 0x0020_e4d0;
/// The camera's view x projection.
const VIEW_PROJECTION: u32 = 0x001f_4590;

/// VU0's FTOI4: the value times 16, truncated, saturated.
fn ftoi4(v: f32) -> i32 {
    (v * 16.0) as i32
}

impl Machine {
    /// A 4x4 matrix's qwords at `a` (each the column the VU code multiplies by a coordinate).
    fn w4b_m4(&self, a: u32) -> [[f32; 4]; 4] {
        std::array::from_fn(|k| self.ram.rv4(a + 0x10 * k as u32))
    }

    /// The point `p` (w taken as 1) through `m` then `vp` (VU0 0xd3's MULAx / MADDAy / MADDAz / MADDw twice), divided
    /// by its w (Q = 1 / w, the VU's division): the projected x, y, z and the clip w.
    fn w4b_project(vp: &[[f32; 4]; 4], m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 4] {
        let mul = |a: &[[f32; 4]; 4], v: [f32; 3]| -> [f32; 4] { std::array::from_fn(|k| a[0][k] * v[0] + a[1][k] * v[1] + a[2][k] * v[2] + a[3][k]) };
        let w = mul(m, p);
        let c = mul(vp, [w[0], w[1], w[2]]);
        let q = ps2_div(1.0, c[3]);
        [c[0] * q, c[1] * q, c[2] * q, c[3]]
    }

    /// VU0 0xd3's window test of a projected point (`p`): true when it passes (every difference above 0).
    fn w4b_inside(&self, p: [f32; 4]) -> bool {
        let (wx, wy) = (self.ram.rf32(WINDOW), self.ram.rf32(WINDOW + 4));
        p[0] - (4096.0 - wx) > 0.0 && p[1] - (4096.0 - wy) > 0.0 && p[2] > 0.0 && wx - p[0] > 0.0 && wy - p[1] > 0.0
    }

    /// The bounds test of 0x107058 / 0x1071e4: the box `lo` .. `hi` with its centre `centre` (record addresses) through
    /// `m` (a matrix's address) and `vp`: the centre's screen position kept at 0x20e4d0; 0 when the centre is on the
    /// window, 1 when it is behind (depth <= 0) or when at least the window's count (at most 8) of the box's corners
    /// are off it, else 0.
    fn w4b_bounds(&mut self, vp: u32, m: u32, lo: u32, hi: u32, centre: u32) -> u32 {
        let vp = self.w4b_m4(vp);
        let m = self.w4b_m4(m);
        let c = self.ram.rv4(centre);
        let pc = Self::w4b_project(&vp, &m, [c[0], c[1], c[2]]);
        for (k, v) in pc.iter().enumerate() {
            self.ram.wi32(CENTRE + 4 * k as u32, ftoi4(*v));
        }
        if self.w4b_inside(pc) {
            return 0;
        }
        if self.ram.ri32(CENTRE + 8) <= 0 {
            return 1;
        }
        let limit = self.ram.ri32(WINDOW + 8).min(8);
        let (a, b) = (self.ram.rv4(lo), self.ram.rv4(hi));
        let mut off = 0;
        for k in 0..8 {
            let p = [if k & 1 != 0 { b[0] } else { a[0] }, if k & 2 != 0 { b[1] } else { a[1] }, if k & 4 != 0 { b[2] } else { a[2] }];
            if !self.w4b_inside(Self::w4b_project(&vp, &m, p)) {
                off += 1;
            }
        }
        (off >= limit) as u32
    }

    /// 0x107058: a part's (`a2`: +0x50 its box's low corner, +0x60 its high one, +0x70 its centre) bounds test with
    /// the matrix `a1` and the view x projection `a0` (`a3`: the window, 0x1f3e90).
    pub(crate) fn f_107058(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let _ = a3;
        self.w4b_bounds(a0, a1, a2 + 0x50, a2 + 0x60, a2 + 0x70)
    }

    /// 0x1071e4: as 0x107058 for a bone's record (+0x60 its box's low corner, +0x70 its high one, +0x80 its centre).
    pub(crate) fn f_1071e4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let _ = a3;
        self.w4b_bounds(a0, a1, a2 + 0x60, a2 + 0x70, a2 + 0x80)
    }

    /// 0x107008: a part's centre (+0x70) alone through `a1` and `a0`: its screen position kept at 0x20e4d0; 1 when it
    /// is off the window.
    pub(crate) fn f_107008(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let _ = a3;
        let vp = self.w4b_m4(a0);
        let m = self.w4b_m4(a1);
        let c = self.ram.rv4(a2 + 0x70);
        let pc = Self::w4b_project(&vp, &m, [c[0], c[1], c[2]]);
        for (k, v) in pc.iter().enumerate() {
            self.ram.wi32(CENTRE + 4 * k as u32, ftoi4(*v));
        }
        (!self.w4b_inside(pc)) as u32
    }

    /// 0x106dc8: the parts of the set `a0`'s model marked by the camera (the matrices `a1`, one per bone or part,
    /// the view x projection `a2`): a part not switched off (flag 2) has its flag 4 cleared and, when it takes the
    /// test (flag 8), is hidden when its bounds are off the window (0x1071e4 by bone for a model with bones, else
    /// 0x107058 by part) or its centre is deeper than the frame's reference less 1 (12.4 fixed point): flag 0x20
    /// set, and 4 when `a3` is not 0; else flag 0x20 cleared.
    pub(crate) fn f_106dc8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let model = self.ram.r32(a0 + 0x1c);
        let mark = |m: &mut Machine, part: u32, hidden: bool| {
            let mut f = m.ram.r16(part);
            if hidden {
                if a3 != 0 {
                    f |= 4;
                }
                f |= 0x20;
            } else {
                f &= !0x20;
            }
            m.ram.w16(part, f);
        };
        let bones = self.ram.r32(model + 0x1c);
        if bones != 0 {
            for i in 0..bones {
                let bone = self.ram.r32(model + 0x18).wrapping_add(i * 0x90);
                let idx = self.ram.ri16(bone + 0xe) as i32;
                if idx < 0 {
                    continue;
                }
                let part = self.ram.r32(model + 8).wrapping_add((idx as u32) << 7);
                let f = self.ram.r16(part);
                if f & 2 != 0 {
                    continue;
                }
                self.ram.w16(part, f & !4);
                if f & 8 == 0 {
                    continue;
                }
                let off = self.f_1071e4(a2, a1.wrapping_add(i << 6), bone, WINDOW) != 0;
                let hidden = off || self.ram.ri32(REFERENCE + 8) - 0x10 < self.ram.ri32(CENTRE + 8);
                mark(self, part, hidden);
            }
        } else {
            for i in 0..self.ram.r32(model + 0xc) {
                let part = self.ram.r32(model + 8).wrapping_add(i << 7);
                let f = self.ram.r16(part);
                if f & 2 != 0 {
                    continue;
                }
                self.ram.w16(part, f & !4);
                if f & 8 == 0 {
                    continue;
                }
                let off = self.f_107058(a2, a1.wrapping_add(i << 6), part, WINDOW) != 0;
                let hidden = off || self.ram.ri32(REFERENCE + 8) - 0x10 < self.ram.ri32(CENTRE + 8);
                mark(self, part, hidden);
            }
        }
    }

    /// 0x106c28: the frame's reference depth: the point A + (A - B) / 4 (A, B the camera records 0x1f4520 / 0x1f4530,
    /// VU0's MULAx / MADDx with 1.25 and -0.25) through the view x projection (0x17ac78) into 0x20e4c0.
    pub(crate) fn f_106c28(&mut self) {
        let a = self.ram.rv4(0x001f_4520);
        let b = self.ram.rv4(0x001f_4530);
        let k = 1.25f32;
        let l = 1.0 - k;
        let p: [f32; 4] = std::array::from_fn(|i| a[i] * k + b[i] * l);
        let sp = self.libc_frame_enter(0x10);
        self.ram.wv4(sp, p);
        self.f_17ac78(REFERENCE, VIEW_PROJECTION, sp, 0, 0, 0, 0, 0.0, 0.0);
        self.libc_frame_leave(sp, 0x10);
    }
}
