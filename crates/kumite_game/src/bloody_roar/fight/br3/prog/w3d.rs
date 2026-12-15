//! The PS2 game's code ported by address (engine addition, `prog`): functions the third porting wave needed.
//!
//! - 0x146ae8 and its closure (0x146e5c, 0x14715c, 0x1475bc): the HUD's gauges (the fighters' life bars and the
//!   beast meters), a task op 21 makes.
//! - 0x117f38: the unturned billboard (as a `Draw2d`, the GS packet left out as in `bgfx`).
//! - 0x131fa8 (a hit: 0x147b90 the weapon trail's start, 0x147e20 the hit flash), 0x13a20c (a point effect),
//!   0x18a5d8 / 0x18a5e8 / 0x18a5fc / 0x18a670 / 0x18a6a8 (flag words).
//! - The weapon trail: its task 0x1a9978, the spline 0x1aab90 / 0x1aaea8, its draw 0x154d50 and the Gouraud
//!   triangle strip / fan 0x17eff0 / 0x17f27c (triangles as `Draw2d`s, the three corners' colours averaged).
//! - 0x16e888 the aimed rotation (with 0x16e7fc), for the pose's parts with flag 0x40.
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use super::super::ram::Ram;
#[allow(unused_imports)]
use super::super::Machine;
use super::bgfx::{xyzf, xyzf_projected};
use super::ps2_div;

/// The pool the gauges' records come from.
const POOL: u32 = 0x001f_4e78;
/// The 2D drawing globals the library reads (0x1f4d70..).
const G: u32 = 0x001f_4d70;

/// The word holding the stack pointer of the stack buffers (as `b13b`'s: the stack at 0x01ff_f000 down).
const STACK_PTR: u32 = 0x01ff_fff0;
const STACK_TOP: u32 = 0x01ff_f000;

/// A stack frame of `n` bytes pushed (16-byte aligned): its address.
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

impl Machine {
    /// 0x117f38: an unturned textured rectangle (the billboard) centred on the 3D point at a1 (a0: the draw flags,
    /// Z offset in its upper word; a2 unused; a3 the colour). The point projected (0x17ac78; nothing if not
    /// visible), the size the floats at 0x1f4d88 times the screen distance 0x1f4450 scaled by the depth (0x117efc),
    /// its height times the field's aspect 0x1f4458; nothing if off the screen's guard band (0x800 +- half the
    /// screen size 0x1f41b0). Z as 0x118688's (flag 0x100: the flags' Z alone), the texture rectangle 0x1f4df8
    /// (flipped by flags 0x20 / 0x40), PRIM the PRIM bits | 0x114 (a textured strip), the texture entry 0x1f4e1c.
    /// The packet bookkeeping (the GIF tags, the buffer's size check and its DMA kick) is left out (`bgfx`).
    pub(crate) fn f_117f38(&mut self, a0: u64, a1: u32, a2: u32, a3: u32) {
        let _ = a2;
        let o = frame_enter(&mut self.ram, 0x40);
        self.billboard_flat(a0, a1, a3, o);
        frame_leave(&mut self.ram, o, 0x40);
    }

    /// 0x117f38's body, its locals at `o` (the projected point +0, the size +0x30 / +0x34).
    fn billboard_flat(&mut self, a0: u64, a1: u32, a3: u32, o: u32) {
        if self.gfx_project(o, a1) != 0 {
            return;
        }
        let dist = self.ram.rf32(0x001f_4450);
        let (f12, f13) = (self.ram.rf32(G + 0x18) * dist, self.ram.rf32(G + 0x1c) * dist);
        self.f_117efc(o + 0x30, o + 0x34, f12, f13);
        let h = (self.ram.ri32(o + 0x34) as f32 * self.ram.rf32(0x001f_4458)) as i32;
        self.ram.wi32(o + 0x34, h);
        let w = self.ram.ri32(o + 0x30);
        let x0 = (self.ram.ri32(G + 0x10) << 4).wrapping_add(self.ram.ri32(o)).wrapping_sub(w >> 1);
        let gx = (self.ram.ri16(0x001f_41b0) as i32) >> 1;
        if (gx + 0x800).wrapping_mul(16) < x0 {
            return;
        }
        let x1 = x0.wrapping_add(w);
        if x1 < (0x800 - gx).wrapping_mul(16) {
            return;
        }
        let y0 = (self.ram.ri32(G + 0x14) << 4).wrapping_add(self.ram.ri32(o + 4)).wrapping_sub(h >> 1);
        let gy = (self.ram.ri16(0x001f_41b2) as i32) >> 1;
        if (gy + 0x800).wrapping_mul(16) < y0 {
            return;
        }
        let y1 = y0.wrapping_add(h);
        if y1 < (0x800 - gy).wrapping_mul(16) {
            return;
        }
        let z = self.gfx_projected_z(a0, o);
        self.ram.wi32(o + 8, z);
        let f = self.ram.ri32(o + 0xc);
        let (u0, u1, v0, v1) = self.gfx_tex_rect(a0);
        let xyz = [xyzf_projected(x0, y0, z, f), xyzf_projected(x1, y0, z, f), xyzf_projected(x0, y1, z, f), xyzf_projected(x1, y1, z, f)];
        let uv = [xyzf(u0, v0, 0), xyzf(u1, v0, 0), xyzf(u0, v1, 0), xyzf(u1, v1, 0)];
        let prim = self.ram.r64(0x001f_4e10) | 0x114;
        let col = self.gfx_rgbaq(a3 as i32 as i64 as u64);
        self.gfx_push_textured(a0, prim, col, uv, xyz, true);
    }

    /// 0x146ae8: the gauge task's update (data a0, message a1): message bit 1 ends it (state 0xf0, then 0xf1 frees
    /// its records and removes the task). State 0 sets it up: with flag 1 (a life bar) two more records copied from
    /// the bar (+0x14) into +0x18 / +0x1c, the three colours set, the full value (+0x34) the fighter's (+0xc) maximum
    /// life (+0x254) and the bars sized (0x14715c with 0x80..0x82); with flag 2 (a beast meter) the bar's colour and
    /// the full value 7680. State 1 each frame: flag 0x20 (hidden) follows the fighter's form (+0x12 >> 4: 3 sets
    /// it, 0 with a meter +0x264 not -2 clears it), the bars sized unless the pause (0x1f4058), then drawn with the
    /// Z buffer's writes on: the frame (+0x10), the bars back to front, the frame count +8 counted.
    pub(crate) fn f_146ae8(&mut self, a0: u32, a1: u32) -> u32 {
        let s = a0;
        if a1 != 0 {
            if a1 & 1 != 0 {
                self.ram.w32(s, 0xf0);
                return 1;
            }
            return 0;
        }
        let fl = |m: &Self| m.ram.r32(s + 4);
        let form = |m: &Self| {
            let v = m.ram.ri16(m.ram.r32(s + 0xc) + 0x12) as i32;
            (if v < 0 { v + 0xf } else { v }) >> 4
        };
        match self.ram.r32(s) {
            1 => {
                if form(self) == 3 {
                    self.ram.w32(s + 4, fl(self) | 0x20);
                }
                let a2 = fl(self);
                if a2 & 0x20 != 0 {
                    let f = self.ram.r32(s + 0xc);
                    if form(self) == 0 && self.ram.ri32(f + 0x264) != -2 {
                        self.ram.w32(s + 4, a2 & !0x20);
                    }
                }
                if self.ram.ri16(0x001f_4058) == 0 {
                    if fl(self) & 1 != 0 {
                        self.f_14715c(s, self.ram.r32(s + 0x14), 0);
                        self.f_14715c(s, self.ram.r32(s + 0x18), 1);
                        self.f_14715c(s, self.ram.r32(s + 0x1c), 2);
                    }
                    if fl(self) & 2 != 0 {
                        self.f_14715c(s, self.ram.r32(s + 0x14), 3);
                    }
                }
                self.f_112f24(1);
                self.f_146e5c(s, self.ram.r32(s + 0x10), 0);
                if fl(self) & 1 != 0 {
                    self.f_146e5c(s, self.ram.r32(s + 0x1c), 1);
                    self.f_146e5c(s, self.ram.r32(s + 0x18), 1);
                    self.f_146e5c(s, self.ram.r32(s + 0x14), 1);
                }
                if fl(self) & 2 != 0 && self.ram.r32(self.ram.r32(0x001f_54f4)) & 0x0040_0000 == 0 {
                    self.f_146e5c(s, self.ram.r32(s + 0x14), 1);
                }
                self.f_112f24(0);
                self.f_11c2d8();
                self.ram.w32(s + 8, self.ram.r32(s + 8).wrapping_add(1));
            }
            0 => {
                if fl(self) & 1 != 0 {
                    let r = self.f_123544(POOL, 0x70);
                    self.ram.w32(s + 0x18, r);
                    let r = self.f_123544(POOL, 0x70);
                    self.ram.w32(s + 0x1c, r);
                    self.f_1475bc(self.ram.r32(s + 0x14), self.ram.r32(s + 0x18), 0.0);
                    self.f_1475bc(self.ram.r32(s + 0x14), self.ram.r32(s + 0x1c), 0.0);
                    self.ram.w32(self.ram.r32(s + 0x14) + 0x58, 0x8040_c0e0);
                    self.ram.w32(self.ram.r32(s + 0x18) + 0x58, 0x8040_40c0);
                    self.ram.w32(self.ram.r32(s + 0x1c) + 0x58, 0x8080_4040);
                    let full = self.ram.ri32(self.ram.r32(s + 0xc) + 0x254) as f32;
                    self.ram.wf32(s + 0x34, full);
                    self.ram.w32(s + 0x30, 0);
                    self.ram.w32(s + 0x3c, 0);
                    self.ram.w32(s + 0x40, 0);
                    self.f_14715c(s, self.ram.r32(s + 0x14), 0x80);
                    self.f_14715c(s, self.ram.r32(s + 0x18), 0x81);
                    self.f_14715c(s, self.ram.r32(s + 0x1c), 0x82);
                }
                if fl(self) & 2 != 0 {
                    self.ram.w32(self.ram.r32(s + 0x14) + 0x58, 0x80e0_5040);
                    self.ram.wf32(s + 0x34, 7680.0);
                }
                self.ram.w32(s, self.ram.r32(s).wrapping_add(1));
                self.ram.w32(s + 8, 0);
            }
            0xf0 => self.ram.w32(s, 0xf1),
            0xf1 => {
                self.f_123424(POOL, self.ram.r32(s + 0x10));
                self.f_123424(POOL, self.ram.r32(s + 0x14));
                if fl(self) & 1 != 0 {
                    self.f_123424(POOL, self.ram.r32(s + 0x18));
                    self.f_123424(POOL, self.ram.r32(s + 0x1c));
                }
                self.f_1254ac(s);
            }
            _ => {}
        }
        0
    }

    /// 0x146e5c: one record a1 of the gauge a0 drawn (nothing with the gauge's flag 0x10, a meter (flag 2) while
    /// 0x1f54f4's flag 0x400000 or hidden (0x20), a life bar while the round state 0x1f5294 is 4). a2 = 0 binds the
    /// record's texture first (0x10dfbc). The draw globals: flags (record flag 2 -> 0x20), scale (+0x50 / +0x54),
    /// UV rectangle (+0x10..), texture (+8), the place (+0x20 / +0x24 plus the screen offset 0x1f41b8 / 0x1f41ba; an
    /// unflipped record (flag 2 clear) moved by its U less the gauge's +0x20), Z (+0x28 + 0xffffff), the size (the
    /// UV size times the scale); flag 1 draws it flipped (0x1156c0), else plain (0x115ce8), colour +0x58. Then
    /// unless paused (0x1f4058), a moving record (flag 4) steps: flag 8 by the step (+0x40..), 0x10 an ease to the
    /// target (+0x30..) over +0x60; its counter (+0x5c) counted down, at 0 the flag 4 cleared.
    pub(crate) fn f_146e5c(&mut self, a0: u32, a1: u32, a2: u32) {
        let (s1, s0) = (a0, a1);
        let f = self.ram.r32(s1 + 4);
        if f & 0x10 != 0 {
            return;
        }
        if f & 2 != 0 {
            if self.ram.r32(self.ram.r32(0x001f_54f4)) & 0x0040_0000 != 0 {
                return;
            }
            if f & 0x20 != 0 {
                return;
            }
        }
        if self.ram.r32(s1 + 4) & 1 != 0 && self.ram.ri16(0x001f_5294) == 4 {
            return;
        }
        if a2 == 0 {
            let set = self.ram.r32(self.ram.r32(s0 + 4) + 0x24);
            self.f_10dfbc(set, self.ram.r32(s0 + 0xc));
        }
        self.ram.w32(G + 0x78, (self.ram.r32(s0) << 4) & 0x20);
        self.ram.w32(G + 0x18, self.ram.r32(s0 + 0x50));
        self.ram.w32(G + 0x1c, self.ram.r32(s0 + 0x54));
        for (d, o) in [(0x88u32, 0x10u32), (0x8c, 0x14), (0x90, 0x18), (0x94, 0x1c), (0xac, 8)] {
            self.ram.w32(G + d, self.ram.r32(s0 + o));
        }
        let mut x = (self.ram.rf32(s0 + 0x20) as i32).wrapping_add(self.ram.ri16(0x001f_41b8) as i32);
        if self.ram.r32(s0) & 2 == 0 {
            let shift = self.ram.ri32(s0 + 0x10).wrapping_sub(self.ram.ri32(s1 + 0x20));
            // (engine: a 4-fighter fight's scaled copy of a gauge moves its bars by the scaled offset, `multi_hud`)
            let shift = if self.ram.r32(s1 + 4) & super::super::multi_hud::GAUGE_SCALED != 0 { (shift as f32 * self.ram.rf32(s0 + 0x50)).round() as i32 } else { shift };
            x = x.wrapping_add(shift);
        }
        self.ram.wi32(G + 8, x);
        let y = (self.ram.rf32(s0 + 0x24) as i32).wrapping_add(self.ram.ri16(0x001f_41ba) as i32);
        self.ram.wi32(G + 0xc, y);
        let z = (self.ram.rf32(s0 + 0x28) as i32).wrapping_add(0x00ff_ffff);
        self.ram.wi32(G + 0x7c, z);
        let w = (self.ram.ri32(s0 + 0x18) as f32 * self.ram.rf32(s0 + 0x50)) as i32;
        self.ram.wi32(G + 0x80, w);
        let h = (self.ram.ri32(s0 + 0x1c) as f32 * self.ram.rf32(s0 + 0x54)) as i32;
        self.ram.wi32(G + 0x84, h);
        let pack = |m: &Self, lo: u32, hi: u32| (m.ram.r32(G + hi) as u64) << 32 | m.ram.r32(G + lo) as u64;
        let (p0, p1, p2) = (pack(self, 0x78, 0x7c), pack(self, 8, 0xc), pack(self, 0x80, 0x84));
        let colour = self.ram.r32(s0 + 0x58);
        if self.ram.r32(s0) & 1 != 0 {
            self.f_1156c0(p0, p1, p2, colour);
        } else {
            self.f_115ce8(p0, p1, p2, colour);
        }
        if self.ram.ri16(0x001f_4058) != 0 {
            return;
        }
        let v1 = self.ram.r32(s0);
        if v1 & 4 == 0 {
            return;
        }
        if v1 & 8 != 0 {
            for o in [0x20u32, 0x24, 0x28] {
                let v = self.ram.rf32(s0 + o) + self.ram.rf32(s0 + o + 0x20);
                self.ram.wf32(s0 + o, v);
            }
        } else if self.ram.r32(s0) & 0x10 != 0 {
            let n = self.ram.ri32(s0 + 0x60) as f32;
            for o in [0x20u32, 0x24, 0x28] {
                let cur = self.ram.rf32(s0 + o);
                let v = ps2_div(self.ram.rf32(s0 + o + 0x10) - cur, n) + cur;
                self.ram.wf32(s0 + o, v);
            }
        }
        let c = self.ram.r32(s0 + 0x5c);
        if c != 0 {
            self.ram.w32(s0 + 0x5c, c.wrapping_sub(1));
        } else {
            self.ram.w32(s0, self.ram.r32(s0) & !4);
        }
    }

    /// 0x14715c: a bar record a1 of the gauge a0 sized for the part a2 (0 the value, 1 the trailing value, 2 the
    /// recoverable value, 3 a meter; bit 0x80 first zeroes the value +0x38). Nothing for a hidden meter (flags 0x22)
    /// or a life bar in round state 4. A life bar (flag 1) follows the fighter's (+0xc) life (+0x244; -1: the
    /// trailing value +0x3c the maximum +0x254): the recoverable part (+0x40) from +0x248, a change starts a hold of
    /// 60 frames (the trailing value kept), after it the trailing value eases to the value by 1/16. A meter (flag
    /// 2) takes the value from +0x264 (the level +0x40: 0 / 1 / 2 by 7680) and its colour from the form and level.
    /// Then the record's width (+0x18) and left (+0x10) from the gauge's left (+0x20) and length (+0x28): a life
    /// bar shrinks from the left (at least 1 wide), a meter grows; with flag 4 or the record's flag 2 both are
    /// set, with flag 8 only the width.
    pub(crate) fn f_14715c(&mut self, a0: u32, a1: u32, a2: u32) {
        let a3 = a0;
        let mut a2 = a2;
        let fl = |m: &Self| m.ram.r32(a3 + 4);
        if fl(self) & 0x22 == 0x22 {
            return;
        }
        if fl(self) & 1 != 0 && self.ram.ri16(0x001f_5294) == 4 {
            return;
        }
        if a2 & 0x80 != 0 {
            self.ram.w32(a3 + 0x38, 0);
            a2 &= !0x80;
        }
        if fl(self) & 1 != 0 {
            let fi = self.ram.r32(a3 + 0xc);
            let life = self.ram.ri32(fi + 0x244);
            if life == -1 {
                let v = self.ram.ri32(fi + 0x254) as f32;
                self.ram.wf32(a3 + 0x3c, v);
            } else {
                let f1 = self.ram.rf32(a3 + 0x38);
                if f1 != life as f32 {
                    if self.ram.r32(a3 + 0x30) == 0 {
                        self.ram.wf32(a3 + 0x3c, f1);
                    }
                    self.ram.w32(a3 + 0x30, 0x3c);
                }
                let fi = self.ram.r32(a3 + 0xc);
                let v = self.ram.ri32(fi + 0x248) as f32;
                self.ram.wf32(a3 + 0x40, v);
                let v = self.ram.ri32(fi + 0x244) as f32;
                self.ram.wf32(a3 + 0x38, v);
                let c = self.ram.r32(a3 + 0x30);
                if c != 0 {
                    self.ram.w32(a3 + 0x30, c.wrapping_sub(1));
                } else {
                    let f0 = self.ram.rf32(a3 + 0x38);
                    let f2 = self.ram.rf32(a3 + 0x3c);
                    if f0 != f2 {
                        self.ram.wf32(a3 + 0x3c, (f0 - f2) * 0.0625 + f2);
                    }
                }
            }
        }
        if fl(self) & 2 != 0 {
            let fi = self.ram.r32(a3 + 0xc);
            let f1 = self.ram.ri32(fi + 0x264) as f32;
            self.ram.wf32(a3 + 0x38, f1);
            if f1 < 7680.0 {
                self.ram.w32(a3 + 0x40, 0);
            } else if self.ram.rf32(a3 + 0x38) < 7680.0 {
                self.ram.wf32(a3 + 0x40, 1.0);
            } else {
                self.ram.wf32(a3 + 0x40, 2.0);
            }
            let v1 = self.ram.r16(self.ram.r32(a3 + 0xc) + 0x12);
            let colour = if v1 & 0xf0 == 0 {
                let f1 = self.ram.rf32(a3 + 0x38);
                if f1 < 7680.0 {
                    Some(0x8080_5000)
                } else if f1 == self.ram.rf32(0x0020_c048) && self.ram.r32(a3 + 8) & 2 != 0 {
                    Some(0xffff_ffff)
                } else {
                    Some(0x8000_8080)
                }
            } else {
                let v = v1 as i16 as i32;
                match (if v < 0 { v + 0xf } else { v }) >> 4 {
                    1 => Some(if self.ram.r32(a3 + 8) & 2 != 0 { 0x8000_ffff } else { 0x8000_00ff }),
                    2 => Some(if self.ram.r32(a3 + 8) & 2 != 0 { 0x80a0_a0a0 } else { 0x8000_a0a0 }),
                    _ => None,
                }
            };
            if let Some(c) = colour {
                self.ram.w32(self.ram.r32(a3 + 0x14) + 0x58, c);
            }
        }
        let f4 = self.ram.ri32(a3 + 0x20) as f32;
        let f3 = self.ram.ri32(a3 + 0x28) as f32;
        let (f2, f1) = match a2 as i32 {
            2 => (self.ram.rf32(a3 + 0x34), self.ram.rf32(a3 + 0x40)),
            1 => (self.ram.rf32(a3 + 0x34), self.ram.rf32(a3 + 0x3c)),
            3 => {
                let v = self.ram.ri16(self.ram.r32(a3 + 0xc) + 0x12) as i32;
                if (if v < 0 { v + 0xf } else { v }) >> 4 == 0 {
                    let f2 = self.ram.rf32(a3 + 0x34);
                    let f1 = self.ram.rf32(a3 + 0x38);
                    if f1 < 7680.0 {
                        (f2, f1)
                    } else {
                        (f2, self.ram.rf32(a3 + 0x38) - 7680.0)
                    }
                } else {
                    (self.ram.rf32(0x0020_c04c), self.ram.rf32(a3 + 0x38))
                }
            }
            _ => (self.ram.rf32(a3 + 0x34), self.ram.rf32(a3 + 0x38)),
        };
        let r0 = self.ram.r32(a1);
        if fl(self) & 1 != 0 {
            if self.ram.ri32(self.ram.r32(a3 + 0xc) + 0x244) == -1 {
                self.ram.w32(a1 + 0x18, 0);
            } else {
                if fl(self) & 4 != 0 || r0 & 2 != 0 {
                    self.ram.wi32(a1 + 0x18, (f3 * ps2_div(f2 - f1, f2)) as i32);
                    self.ram.wi32(a1 + 0x10, (f4 + f3 * ps2_div(f1, f2)) as i32);
                } else if fl(self) & 8 != 0 {
                    self.ram.wi32(a1 + 0x18, (f3 * ps2_div(f2 - f1, f2)) as i32);
                }
                let v = self.ram.ri32(a1 + 0x18);
                self.ram.wi32(a1 + 0x18, if v > 0 { v } else { 1 });
            }
        }
        let v1 = fl(self);
        if v1 & 2 != 0 {
            if v1 & 4 != 0 || self.ram.r32(a1) & 2 != 0 {
                self.ram.wi32(a1 + 0x18, ps2_div(f3 * f1, f2) as i32);
                self.ram.wi32(a1 + 0x10, (f4 + (f3 - f3 * ps2_div(f1, f2))) as i32);
            } else if self.ram.r32(a3 + 4) & 8 != 0 {
                self.ram.wi32(a1 + 0x18, ps2_div(f3 * f1, f2) as i32);
            }
        }
    }

    /// 0x1475bc: the gauge record a0 copied into a1 (its words 0..0x60 but 0x2c, 0x3c, 0x4c), the depth +0x28 moved
    /// by f12.
    pub(crate) fn f_1475bc(&mut self, a0: u32, a1: u32, f12: f32) {
        for o in (0..0x64u32).step_by(4) {
            match o {
                0x2c | 0x3c | 0x4c => {}
                0x28 => {
                    let v = f12 + self.ram.rf32(a0 + 0x28);
                    self.ram.wf32(a1 + 0x28, v);
                }
                _ => {
                    let v = self.ram.r32(a0 + o);
                    self.ram.w32(a1 + o, v);
                }
            }
        }
    }

    /// 0x18a5d8: the global word gp-0x6914 (0x20d5dc) gets the bits a0.
    pub(crate) fn f_18a5d8(&mut self, a0: u32) {
        let v = a0 | self.ram.r32(0x0020_d5dc);
        self.ram.w32(0x0020_d5dc, v);
    }

    /// 0x18a5e8: the global word gp-0x6914 (0x20d5dc) loses the bits a0.
    pub(crate) fn f_18a5e8(&mut self, a0: u32) {
        let v = !a0 & self.ram.r32(0x0020_d5dc);
        self.ram.w32(0x0020_d5dc, v);
    }

    /// The model object a0's part record for the slot a1 (its model's (+0x10) set's (+0x1c) slot table (+0x28)
    /// gives the part, the records 0x70 bytes from +0x18).
    fn part_record(&self, a0: u32, a1: u32) -> u32 {
        let tab = self.ram.r32(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c) + 0x28);
        let part = self.ram.ri16(a1.wrapping_mul(2).wrapping_add(tab)) as i32;
        (part.wrapping_mul(0x70) as u32).wrapping_add(self.ram.r32(a0 + 0x18))
    }

    /// 0x18a5fc: the model object a0's part for the slot a1 gets the flags a2 (its record's +4).
    pub(crate) fn f_18a5fc(&mut self, a0: u32, a1: u32, a2: u32) {
        let r = self.part_record(a0, a1);
        let v = a2 | self.ram.r32(r + 4);
        self.ram.w32(r + 4, v);
    }

    /// 0x18a670: the model object a0's part for the slot a1 gets the bits a2 in its record's first word.
    pub(crate) fn f_18a670(&mut self, a0: u32, a1: u32, a2: u32) {
        let r = self.part_record(a0, a1);
        let v = a2 | self.ram.r32(r);
        self.ram.w32(r, v);
    }

    /// 0x18a6a8: the model object a0's part for the slot a1 loses the bits a2 of its record's first word.
    pub(crate) fn f_18a6a8(&mut self, a0: u32, a1: u32, a2: u32) {
        let r = self.part_record(a0, a1);
        let v = !a2 & self.ram.r32(r);
        self.ram.w32(r, v);
    }

    /// 0x13a20c: a point effect made on the fighter a0 (a1 unused) at its slot a2 (mapped through the form's slot
    /// table: +0x114's +0x28, or +0x2c with the form's flag 4, which also mirrors the vector a3's x in place): the
    /// first of the 20 records (0x40 bytes, the fighter's +0x150's +0x3c) whose flags have bit 1 or 2 gets flags 8,
    /// the camera 0x1f41c0, the vector a3 (+0x10), the vector's point (w = 1) through the slot's matrix (+0x30),
    /// its w (+0x2c) and the slot (+8). The slot's number, or -1 when no record is free or the slot is not in the
    /// model.
    pub(crate) fn f_13a20c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let _ = a1;
        let (s1, s3, s2) = (a0, a2, a3);
        for s4 in 0..0x14u32 {
            let s0 = (s4 << 6).wrapping_add(self.ram.r32(self.ram.r32(s1 + 0x150) + 0x3c));
            if self.ram.r32(s0) & 3 == 0 {
                continue;
            }
            let s5 = self.ram.r32(s1 + 0x110);
            let tab = if self.ram.r32(self.ram.r32(s1 + 0x114)) & 4 != 0 {
                let x = -self.ram.rf32(s2);
                self.ram.wf32(s2, x);
                self.ram.r32(self.ram.r32(s1 + 0x114) + 0x2c)
            } else {
                self.ram.r32(self.ram.r32(s1 + 0x114) + 0x28)
            };
            let slot = if (s3 as i32) < self.ram.ri16(tab) as i32 { self.ram.ri16(s3.wrapping_mul(2).wrapping_add(tab) + 2) as i32 as u32 } else { s3 };
            let a1 = self.f_16e40c(s5, slot);
            if (a1 as i32) < 0 {
                continue;
            }
            self.ram.w32(s0, 8);
            self.ram.w32(s0 + 4, 0x001f_41c0);
            self.ram.w32(s0 + 0xc, 0);
            self.ram.copy(s0 + 0x10, s2, 16);
            let v = self.ram.rv4(s2);
            let p = [v[0], v[1], v[2], 1.0];
            let m = (a1 << 6).wrapping_add(self.ram.r32(s5 + 0x1c));
            let c = [self.ram.rv4(m), self.ram.rv4(m + 0x10), self.ram.rv4(m + 0x20), self.ram.rv4(m + 0x30)];
            let mut r = [0.0f32; 4];
            for (k, rk) in r.iter_mut().enumerate() {
                *rk = c[0][k] * p[0] + c[1][k] * p[1] + c[2][k] * p[2] + c[3][k] * p[3];
            }
            self.ram.wv4(s0 + 0x30, r);
            self.ram.w32(s0 + 0x2c, self.ram.r32(s2 + 0xc));
            self.ram.w32(s0 + 8, s3);
            return s3;
        }
        u32::MAX
    }

    /// 0x13a3a0: as 0x13a20c for a point between two of the fighter `a0`'s slots: the first free record of the
    /// fighter's 20 (+0x150's +0x3c, 0x40 bytes each, free while +0 & 3) taken by the slots `a2` and `a4` (t0;
    /// through the side's slot table +0x114's +0x28, or +0x2c with the vector's x negated when the side is flipped)
    /// found in the model (0x16e40c): +0 0x20000008, +4 the camera 0x1f41c0, +0xc the second slot, +0x10 the vector
    /// `a3`, +0x30 the vector's point (w = 1) through the first slot's matrix times `f12` plus through the second's
    /// times 1 - `f12` (w the first's), +0x3c `f12`, +0x2c the vector's w, +8 `a2`. The slot `a2`, or -1 when no
    /// record is free or a slot is not in the model.
    pub(crate) fn f_13a3a0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, f12: f32) -> u32 {
        let _ = a1;
        let (s3, s6, s5, s7) = (a0, a2, a3, a4);
        let point = |m: &Self, model: u32, slot: u32, p: [f32; 4]| -> [f32; 4] {
            let a = (slot << 6).wrapping_add(m.ram.r32(model + 0x1c));
            let c = [m.ram.rv4(a), m.ram.rv4(a + 0x10), m.ram.rv4(a + 0x20), m.ram.rv4(a + 0x30)];
            std::array::from_fn(|k| c[0][k] * p[0] + c[1][k] * p[1] + c[2][k] * p[2] + c[3][k] * p[3])
        };
        for fp in 0..0x14u32 {
            let s1 = (fp << 6).wrapping_add(self.ram.r32(self.ram.r32(s3 + 0x150) + 0x3c));
            if self.ram.r32(s1) & 3 == 0 {
                continue;
            }
            let s4 = self.ram.r32(s3 + 0x110);
            let tab = if self.ram.r32(self.ram.r32(s3 + 0x114)) & 4 != 0 {
                let x = -self.ram.rf32(s5);
                self.ram.wf32(s5, x);
                self.ram.r32(self.ram.r32(s3 + 0x114) + 0x2c)
            } else {
                self.ram.r32(self.ram.r32(s3 + 0x114) + 0x28)
            };
            let n = self.ram.ri16(tab) as i32;
            let first = if (s6 as i32) < n { self.ram.ri16(s6.wrapping_mul(2).wrapping_add(tab) + 2) as i32 as u32 } else { s6 };
            let second = if (s7 as i32) < n { self.ram.ri16(s7.wrapping_mul(2).wrapping_add(tab) + 2) as i32 as u32 } else { s7 };
            let first = self.f_16e40c(s4, first);
            if (first as i32) < 0 {
                continue;
            }
            let second = self.f_16e40c(s4, second);
            if (second as i32) < 0 {
                continue;
            }
            self.ram.w32(s1, 0x2000_0008);
            self.ram.w32(s1 + 4, 0x001f_41c0);
            self.ram.w32(s1 + 0xc, second);
            self.ram.copy(s1 + 0x10, s5, 16);
            let v = self.ram.rv4(s5);
            let p = [v[0], v[1], v[2], 1.0];
            let b = point(self, s4, second, p);
            let a = point(self, s4, first, p);
            // VMULAx.xyz (a x t) then VMADDx.xyz (+ b x (1 - t)); w kept from a (VMOVE.w)
            let u = 1.0 - f12;
            let r = [a[0] * f12 + b[0] * u, a[1] * f12 + b[1] * u, a[2] * f12 + b[2] * u, a[3]];
            self.ram.wv4(s1 + 0x30, r);
            self.ram.wf32(s1 + 0x3c, f12);
            self.ram.w32(s1 + 0x2c, self.ram.r32(s5 + 0xc));
            self.ram.w32(s1 + 8, s6);
            return s6;
        }
        u32::MAX
    }

    /// 0x131fa8: the fighter a0 hit with the motion a1 (a2 handed on as the trail's colour word): the trail's
    /// times from +0x7f8 (or +0x274, less 3), +0x7fc (or +0x270) and +0x800 (or 4), in 1/256 of the frame step
    /// +0x21c; with the trail mode +0x7f4 2 (or -1 in a beast form) the moves 10, 0xe, 0x11, 0x14 (mode -1 only
    /// 10 and 0xe) start a weapon trail (0x147b90); then with the fighter's flag 0x20000 and its move not 0x11f the
    /// hit flash (0x147e20) and for a motion >= 0 the sound 0x125 of bank 0x300.
    pub(crate) fn f_131fa8(&mut self, a0: u32, a1: u32, a2: u32) {
        let (s0, s1, t1) = (a0, a1 as i32, a2);
        let div = |m: &Self, v: i32| {
            let d = m.ram.ri32(s0 + 0x21c);
            if d == 0 {
                0
            } else {
                v.wrapping_div(d)
            }
        };
        let a3 = self.ram.ri32(s0 + 0x7f8);
        let a3 = if a3 < 0 { div(self, self.ram.ri32(s0 + 0x274)).wrapping_sub(3) } else { div(self, a3 << 8) };
        let v = self.ram.ri32(s0 + 0x7fc);
        let a2 = div(self, if v < 0 { self.ram.ri32(s0 + 0x270) } else { v << 8 });
        let t0 = self.ram.ri32(s0 + 0x800);
        let t0 = if t0 < 0 { 4 } else { div(self, t0 << 8) };
        let mode = self.ram.ri32(s0 + 0x7f4);
        let id = match mode {
            2 => match s1 {
                0xe | 0xa | 0x11 | 0x14 => Some(s1),
                _ => None,
            },
            -1 if self.ram.r16(s0 + 0x12) & 0xf0 != 0 => match s1 {
                0xe | 0xa => Some(s1),
                _ => None,
            },
            _ => None,
        };
        if let Some(id) = id {
            self.f_147b90(s0, id as u32, a2 as u32, a3 as u32, t0 as u32, t1);
        }
        if self.ram.r32(s0 + 0x134) & 0x20000 != 0 && self.ram.ri32(s0 + 0x220) != 0x11f {
            self.f_147e20(s0, s1 as u32);
            if s1 >= 0 {
                self.f_1c5128(0x300, 0x125);
            }
        }
    }

    /// 0x147b90: a weapon trail started on the fighter a0 for the move a1 (10, 0xe, 0x11 or 0x14; its row by the
    /// move table 0x1f61b0, through 0x1f61c0 when mirrored), a2 the end time, a3 the start time (< 0xf1, not
    /// after the end), a4 (t0, >= 0) the fade time, a5 (t1) the colour (low 16 bits 0: the character's from
    /// 0x1f63f0, else the high half << 8 plus the table's entry for the low 4 bits). Nothing in a beast form 3 or
    /// with +0x278 > 0. The character's (+0xe) trail table (0x1f63b0) gives up to three pairs of slots: each a trail
    /// task (priority 0x19, update 0x1a9978, 0x40 bytes).
    pub(crate) fn f_147b90(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) {
        let (s4, s6, fp, s7) = (a0, a3, a4, a5);
        if s4 == 0 || s6 >= 0xf1 || (a2.wrapping_sub(s6) as i32) < 0 || (fp as i32) < 0 {
            return;
        }
        let v = self.ram.ri16(s4 + 0x12) as i32;
        if (if v < 0 { v + 0xf } else { v }) >> 4 == 3 {
            return;
        }
        if self.ram.ri32(s4 + 0x278) > 0 {
            return;
        }
        let mut row = 0u32;
        if a1 != self.ram.r32(0x001f_61b0) {
            let mut s2 = 1u32;
            loop {
                row += 1;
                if s2 >= 4 || a1 == self.ram.r32(0x001f_61b0 + s2 * 4) {
                    break;
                }
                s2 += 1;
            }
        }
        if self.ram.r32(self.ram.r32(s4 + 0x114)) & 4 != 0 {
            row = self.ram.r32(0x001f_61c0 + row * 4);
        }
        if !matches!(a1 as i32, 0xe | 0xa | 0x11 | 0x14) {
            return;
        }
        let s5 = row.wrapping_mul(0x18);
        let low = 0x001f_63f0 + (s7 & 0xf) * 4;
        let high = (s7 & 0xffff_0000) << 8;
        for s2 in 0..3u32 {
            let t = self.ram.r32(0x001f_63b0u32.wrapping_add((self.ram.ri16(s4 + 0xe) as i32 as u32) << 2));
            let s1 = self.ram.r32(t.wrapping_add((s2 << 3).wrapping_add(s5)));
            if s1 == 0 {
                continue;
            }
            let s3 = self.ram.r32(t.wrapping_add(((s2 << 3) | 4).wrapping_add(s5)));
            let s0 = self.f_1248ac(0x19, 0x001a_9978, 0x40);
            if s0 == 0 {
                continue;
            }
            self.ram.w32(s0 + 8, s6);
            self.ram.w32(s0 + 0xc, a2.wrapping_sub(s6));
            self.ram.w32(s0 + 0x10, fp);
            self.ram.w32(s0, 0);
            let m = self.ram.r32(s4 + 0x110);
            self.ram.w32(s0 + 0x14, m);
            let v = self.f_16e40c(m, s1);
            self.ram.w32(s0 + 0x18, v);
            let v = self.f_16e40c(self.ram.r32(s0 + 0x14), s3);
            self.ram.w32(s0 + 0x1c, v);
            for o in [0x20u32, 0x24, 0x28, 0x30, 0x34, 0x38] {
                self.ram.w32(s0 + o, 0);
            }
            let c = if s7 & 0xffff != 0 {
                high.wrapping_add(self.ram.r32(low))
            } else {
                let k = (self.ram.ri16(s4 + 0xe) as i32 as u32) << 2;
                self.ram.r32(0x001f_63f0u32.wrapping_add(k))
            };
            self.ram.w32(s0 + 0x3c, c);
        }
    }

    /// 0x147e20: the hit flash on the fighter a0 at its slot a1 (mapped through the form's slot table): the flash
    /// globals (0x1f4240 the fighter, 0x1f4238 the slot's matrix, 0x1f4228 the colour 0x808080, 0x1f421c 0,
    /// 0x1f4220 0x11) and the message 0x800 sent to the tasks (0x124d98).
    pub(crate) fn f_147e20(&mut self, a0: u32, a1: u32) {
        let s0 = a0;
        let v1 = self.ram.r32(s0 + 0x114);
        let tab = if self.ram.r32(v1) & 4 != 0 { self.ram.r32(v1 + 0x2c) } else { self.ram.r32(v1 + 0x28) };
        let slot = if (a1 as i32) < self.ram.ri16(tab) as i32 { self.ram.ri16((a1 << 1).wrapping_add(tab) + 2) as i32 as u32 } else { a1 };
        let v = self.f_16e40c(self.ram.r32(s0 + 0x110), slot);
        let g = 0x001f_4070;
        self.ram.w32(g + 0x1d0, s0);
        let m = (v << 6).wrapping_add(self.ram.r32(self.ram.r32(s0 + 0x110) + 0x1c));
        self.ram.w32(g + 0x1c8, m);
        self.ram.w32(g + 0x1b8, 0x0080_8080);
        self.ram.w32(g + 0x1ac, 0);
        self.ram.w32(g + 0x1b0, 0x11);
        self.f_124d98(0x800, 1);
    }

    /// The identity matrix written at `a` (the program's VSUB / VADD.w / VMR32 sequence).
    fn put_identity(&mut self, a: u32) {
        for r in 0..4u32 {
            let mut row = [0.0f32; 4];
            row[r as usize] = 1.0;
            self.ram.wv4(a + 0x10 * r, row);
        }
    }

    /// 0x16e7fc: a0 = the matrix a1 turned about Z by the game angle a2 (0x10000 a turn; the sine table's entries
    /// (a2 + 2) >> 2 and that + 0x1000): a1 x Rz, Rz's rows (c, s, 0, 0), (-s, c, 0, 0) (0x16f2c4).
    pub(crate) fn f_16e7fc(&mut self, a0: u32, a1: u32, a2: u32) {
        let i = (a2.wrapping_add(2) as i32 >> 2) as u32;
        let t = self.ram.r32(0x0020_c4d4);
        let c = self.ram.rf32(t.wrapping_add((i.wrapping_add(0x1000) & 0x3fff) << 2));
        let s = self.ram.rf32(t.wrapping_add((i & 0x3fff) << 2));
        let sp = frame_enter(&mut self.ram, 0x40);
        self.put_identity(sp);
        self.ram.wf32(sp, c);
        self.ram.wf32(sp + 4, s);
        self.ram.wf32(sp + 0x10, -s);
        self.ram.wf32(sp + 0x14, c);
        self.f_16f2c4(a0, sp, a1);
        frame_leave(&mut self.ram, sp, 0x40);
    }

    /// 0x16e888: the aimed rotation: a0 = the matrix a1 turned to face along the vector a2: about X by the
    /// direction of (a2.z, |a2.xy|) (0x16e778), then about Z by minus the direction of (a2.x, a2.y) (0x16e7fc),
    /// the directions by the program's table (0x120c5c).
    pub(crate) fn f_16e888(&mut self, a0: u32, a1: u32, a2: u32) {
        let (s3, s1, s0) = (a0, a1, a2);
        let v0 = self.f_120c5c(self.ram.rf32(s0), self.ram.rf32(s0 + 4));
        let x = self.ram.rf32(s0);
        let y = self.ram.rf32(s0 + 4);
        // sqrt.s (the C library's sqrtf only for a NaN, which a sum of squares is not)
        let f0 = (x * x + y * y).sqrt();
        let s2 = v0.wrapping_neg();
        let s0 = self.f_120c5c(self.ram.rf32(s0 + 8), f0);
        let sp = frame_enter(&mut self.ram, 0x40);
        self.put_identity(sp);
        self.f_16f2c4(sp, sp, s1);
        self.f_16e778(sp, sp, s0);
        self.f_16e7fc(s3, sp, s2);
        frame_leave(&mut self.ram, sp, 0x40);
    }

    // ---- the weapon trail (0x147b90's task)

    /// 0x1a9978: the weapon trail task's update (data a0, message a1; message bit 1 ends it: state 0xf0 frees its
    /// six buffers, 0xf1 removes the task). State 0 (not while paused 0x1f4058): any of the delay +8, the length
    /// +0xc, the fade +0x10 negative ends it; the delay counted down, then the buffers (pool 0x1f4e78): +0x20 the
    /// eight samples' steps, +0x24 / +0x28 eight points of the two edges, +0x30 the knots (0, 6, 12, ..), +0x34 /
    /// +0x38 the two edges' spline moments; the delay set to the fade. State 1 (with both fighters 0x1f54f8 /
    /// 0x1f54fc): drawn (0x154d50), then unless paused, while the length or the fade lasts, the samples shifted by
    /// one, the newest the parts' (+0x18, +0x1c of the object +0x14) origins (+0x90), the knots' total +0x2c, the
    /// splines solved (0x1aab90); the length then the fade counted down, at the end state 0xf0.
    pub(crate) fn f_1a9978(&mut self, a0: u32, a1: u32) -> u32 {
        let s1 = a0;
        if a1 != 0 {
            if a1 & 1 != 0 {
                self.ram.w32(s1, 0xf0);
                return 1;
            }
            return 0;
        }
        match self.ram.ri32(s1) {
            1 => {
                if self.ram.r32(0x001f_54f8) == 0 || self.ram.r32(0x001f_54fc) == 0 {
                    return 0;
                }
                self.f_154d50(s1, 0);
                if self.ram.ri16(0x001f_4058) != 0 {
                    return 0;
                }
                if self.ram.r32(s1 + 0xc).wrapping_add(self.ram.r32(s1 + 0x10)) != 0 {
                    self.ram.w32(s1 + 0x2c, 0);
                    for a2 in (1..=7u32).rev() {
                        let st = self.ram.r32(s1 + 0x20) + a2 * 4;
                        let v = self.ram.r32(st - 4);
                        self.ram.w32(st, v);
                        let e = self.ram.r32(s1 + 0x24) + a2 * 16;
                        self.ram.copy(e, e - 0x10, 16);
                        let e = self.ram.r32(s1 + 0x28) + a2 * 16;
                        self.ram.copy(e, e - 0x10, 16);
                        let t = self.ram.r32(s1 + 0x2c).wrapping_add(self.ram.r32(self.ram.r32(s1 + 0x20) + a2 * 4));
                        self.ram.w32(s1 + 0x2c, t);
                    }
                    self.ram.w32(self.ram.r32(s1 + 0x20), 1);
                    let a3 = self.ram.r32(s1 + 0x2c).wrapping_add(self.ram.r32(self.ram.r32(s1 + 0x20)));
                    self.ram.w32(s1 + 0x2c, a3);
                    let parts = self.ram.r32(self.ram.r32(s1 + 0x14) + 0x14);
                    let p = self.ram.r32(s1 + 0x18).wrapping_mul(0xb0).wrapping_add(parts) + 0x90;
                    self.ram.copy(self.ram.r32(s1 + 0x24), p, 16);
                    let p = self.ram.r32(s1 + 0x1c).wrapping_mul(0xb0).wrapping_add(parts) + 0x90;
                    self.ram.copy(self.ram.r32(s1 + 0x28), p, 16);
                    self.f_1aab90(self.ram.r32(s1 + 0x30), self.ram.r32(s1 + 0x24), self.ram.r32(s1 + 0x34), a3);
                    let n = self.ram.r32(s1 + 0x2c);
                    self.f_1aab90(self.ram.r32(s1 + 0x30), self.ram.r32(s1 + 0x28), self.ram.r32(s1 + 0x38), n);
                }
                let v = self.ram.r32(s1 + 0xc);
                if v != 0 {
                    self.ram.w32(s1 + 0xc, v.wrapping_sub(1));
                    return 0;
                }
                let v = self.ram.r32(s1 + 0x10);
                if v != 0 {
                    self.ram.w32(s1 + 0x10, v.wrapping_sub(1));
                    if v.wrapping_sub(1) != 0 {
                        return 0;
                    }
                }
                self.ram.w32(s1, 0xf0);
            }
            0 => {
                if self.ram.ri16(0x001f_4058) != 0 {
                    return 0;
                }
                if self.ram.ri32(s1 + 8) < 0 || self.ram.ri32(s1 + 0xc) < 0 || self.ram.ri32(s1 + 0x10) < 0 {
                    self.ram.w32(s1, 0xf0);
                    return 0;
                }
                let d = self.ram.ri32(s1 + 8);
                if d > 0 {
                    self.ram.wi32(s1 + 8, d - 1);
                    return 0;
                }
                for (o, n) in [(0x20u32, 0x20u32), (0x24, 0x80), (0x28, 0x80), (0x30, 0x20), (0x34, 0x80), (0x38, 0x80)] {
                    let b = self.f_123544(POOL, n);
                    self.ram.w32(s1 + o, b);
                }
                for a2 in 0..8u32 {
                    self.ram.w32(self.ram.r32(s1 + 0x20) + a2 * 4, 0);
                    self.ram.wf32(self.ram.r32(s1 + 0x30) + a2 * 4, a2 as f32 * 6.0);
                    for o in [0x28u32, 0x24, 0x34, 0x38] {
                        let row = self.ram.r32(s1 + o) + a2 * 16;
                        for k in 0..4 {
                            self.ram.w32(row + k * 4, 0);
                        }
                    }
                }
                self.ram.w32(s1 + 8, self.ram.r32(s1 + 0x10));
                self.ram.w32(s1 + 0x2c, 0);
                self.ram.w32(s1, self.ram.r32(s1).wrapping_add(1));
            }
            0xf0 => {
                for o in [0x20u32, 0x24, 0x28, 0x30, 0x34, 0x38] {
                    let b = self.ram.r32(s1 + o);
                    if b != 0 {
                        self.f_123424(POOL, b);
                        self.ram.w32(s1 + o, 0);
                    }
                }
                self.ram.w32(s1, 0xf1);
            }
            0xf1 => self.f_1254ac(s1),
            _ => {}
        }
        0
    }

    /// 0x1aab90: a cubic spline's second moments a2 (rows of xyz) through the a3 points a1 at the knots a0 (floats):
    /// nothing under 4 points; the ends' moments 0, the steps (0x2105c0) and slopes (0x210640) per axis, then the
    /// tridiagonal system solved forward (the diagonal in 0x210640's rows from 1) and back.
    pub(crate) fn f_1aab90(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        const H: u32 = 0x0021_05c0;
        const D: u32 = 0x0021_0640;
        let (t8, n) = (a0, a3 as i32);
        if n < 4 {
            return;
        }
        let n = n as u32;
        let m = |i: u32, k: u32| a2.wrapping_add(i * 16 + k * 4);
        let h = |i: u32, k: u32| H + i * 16 + k * 4;
        let d = |i: u32, k: u32| D + i * 16 + k * 4;
        let t = |s: &Self, i: u32| s.ram.rf32(t8 + i * 4);
        for k in 0..3 {
            self.ram.w32(m(0, k), 0);
            self.ram.w32(m(n - 1, k), 0);
        }
        for i in 0..n - 1 {
            for k in 0..3 {
                let hk = t(self, i + 1) - t(self, i);
                self.ram.wf32(h(i, k), hk);
                let p1 = self.ram.rf32(a1.wrapping_add((i + 1) * 16 + k * 4));
                let p0 = self.ram.rf32(a1.wrapping_add(i * 16 + k * 4));
                self.ram.wf32(d(i + 1, k), ps2_div(p1 - p0, hk));
            }
        }
        for k in 0..3 {
            let v = (self.ram.rf32(d(2, k)) - self.ram.rf32(d(1, k))) - self.ram.rf32(h(0, k)) * self.ram.rf32(m(0, k));
            self.ram.wf32(m(1, k), v);
        }
        for k in 0..3 {
            let v = t(self, 2) - t(self, 0);
            self.ram.wf32(d(1, k), v + v);
        }
        let mut i = 1;
        while (i as i32) < n as i32 - 2 {
            for k in 0..3 {
                let f2 = ps2_div(self.ram.rf32(h(i, k)), self.ram.rf32(d(i, k)));
                let v = (self.ram.rf32(d(i + 2, k)) - self.ram.rf32(d(i + 1, k))) - f2 * self.ram.rf32(m(i, k));
                self.ram.wf32(m(i + 1, k), v);
                let w = t(self, i + 2) - t(self, i);
                let v = (w + w) - f2 * self.ram.rf32(h(i, k));
                self.ram.wf32(d(i + 1, k), v);
            }
            i += 1;
        }
        for k in 0..3 {
            let v = self.ram.rf32(m(n - 2, k)) - self.ram.rf32(h(n - 2, k)) * self.ram.rf32(m(n - 1, k));
            self.ram.wf32(m(n - 2, k), v);
        }
        let mut i = n as i32 - 2;
        while i > 0 {
            let iu = i as u32;
            for k in 0..3 {
                let v = self.ram.rf32(m(iu, k)) - self.ram.rf32(h(iu, k)) * self.ram.rf32(m(iu + 1, k));
                self.ram.wf32(m(iu, k), ps2_div(v, self.ram.rf32(d(iu, k))));
            }
            i -= 1;
        }
    }

    /// 0x1aaea8: the spline (knots a1, points a2, moments a3) at the sample a0 (six samples a knot step) into the
    /// vector a4 (t0), computed in the globals 0x1f4070.. as the program does: with u the sample less its knot and
    /// h the step, ((((M1 - M0) u / h + 3 M0) u + (P1 - P0) / h - (2 M0 + M1) h) u + P0 (the w lanes as the VU
    /// leaves them).
    pub(crate) fn f_1aaea8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        const G0: u32 = 0x001f_4070;
        let t1 = a4;
        let seg = (a0 as i32).wrapping_div(6) as u32;
        let tk = self.ram.rf32(a1.wrapping_add(seg << 2));
        let f2 = self.ram.rf32(a1.wrapping_add(seg << 2) + 4) - tk;
        let f1 = a0 as i32 as f32 - tk;
        let (m0, m1) = (a3.wrapping_add(seg << 4), a3.wrapping_add((seg << 4) + 0x10));
        let (p0, p1) = (a2.wrapping_add(seg << 4), a2.wrapping_add((seg << 4) + 0x10));
        self.ram.wv4(G0 + 0x40, [f1; 4]);
        self.ram.wv4(G0 + 0x50, [f2; 4]);
        self.ram.wv4(G0 + 0x60, [3.0; 4]);
        self.ram.wv4(G0 + 0x70, [2.0; 4]);
        let op = |s: &mut Self, dst: u32, a: u32, b: u32, f: fn(f32, f32) -> f32| {
            let (x, y) = (s.ram.rv4(a), s.ram.rv4(b));
            s.ram.wv4(dst, std::array::from_fn(|k| f(x[k], y[k])));
        };
        let add = |x: f32, y: f32| x + y;
        let sub = |x: f32, y: f32| x - y;
        let mul = |x: f32, y: f32| x * y;
        let q = ps2_div(1.0, f2);
        let mulq = |s: &mut Self, a: u32| {
            let v = s.ram.rv4(a);
            s.ram.wv4(a, [v[0] * q, v[1] * q, v[2] * q, v[3]]);
        };
        let copy3 = |s: &mut Self, dst: u32, src: u32| {
            for k in 0..3 {
                let v = s.ram.r32(src + k * 4);
                s.ram.w32(dst + k * 4, v);
            }
        };
        op(self, G0, m1, m0, sub);
        op(self, G0, G0, G0 + 0x40, mul);
        mulq(self, G0);
        copy3(self, G0 + 0x10, m0);
        op(self, G0 + 0x10, G0 + 0x10, G0 + 0x60, mul);
        op(self, G0, G0, G0 + 0x10, add);
        op(self, G0, G0, G0 + 0x40, mul);
        op(self, G0 + 0x10, p1, p0, sub);
        mulq(self, G0 + 0x10);
        copy3(self, G0 + 0x20, m0);
        op(self, G0 + 0x20, G0 + 0x20, G0 + 0x70, mul);
        op(self, G0 + 0x20, G0 + 0x20, m1, add);
        op(self, G0 + 0x20, G0 + 0x20, G0 + 0x50, mul);
        op(self, G0 + 0x10, G0 + 0x10, G0 + 0x20, sub);
        op(self, G0, G0, G0 + 0x10, add);
        op(self, G0, G0, G0 + 0x40, mul);
        op(self, G0, G0, p0, add);
        self.ram.copy(t1, G0, 16);
    }

    /// 0x154d50: the weapon trail a0 drawn (with at least 2 samples +0x2c): the blend form (0x11176c 0, 5), the
    /// alpha test (0x111e68), PRIM's ABE (0x111738); each knot step of six samples, the alpha fading along the
    /// trail from +0x3f (scaled by the fade +0x10 / +0x8), the colour +0x3c. Mode a1 0: both edges sampled
    /// (0x1aaea8) alternately into one triangle strip (0x17eff0); else a fan from the edges' midpoint along one edge
    /// and back along the other (0x17f27c). The packet flushed (0x11c2d8). Its stack buffers (points 0x2000 bytes,
    /// the second edge's 0x2000, the colours 0x800) are a frame of the engine's stack.
    pub(crate) fn f_154d50(&mut self, a0: u32, a1: u32) {
        let s3 = a0;
        let v1 = self.ram.ri32(s3 + 0x2c);
        if v1 < 2 {
            return;
        }
        let sp = frame_enter(&mut self.ram, 0x4810);
        let (pa, pb, pc) = (sp, sp + 0x2000, sp + 0x4000);
        let s0 = self.ram.r8(s3 + 0x3f) as i32;
        let f22 = ps2_div(s0 as f32, (v1 - 1) as f32);
        let f24 = f22 / 6.0;
        let f20 = ps2_div(self.ram.ri32(s3 + 0x10) as f32, self.ram.ri32(s3 + 8) as f32);
        self.f_11176c(0, 5);
        self.f_111e68(0x11, 7, 0, 0);
        self.f_111738(0, 1, 0);
        let f23 = s0 as f32;
        let mut s4: u32 = 0;
        let ev = |s: &mut Self, i: u32, pts: u32, mom: u32, out: u32| {
            let knots = s.ram.r32(s3 + 0x30);
            let (p, m) = (s.ram.r32(s3 + pts), s.ram.r32(s3 + mom));
            s.f_1aaea8(i, knots, p, m, out);
        };
        let mut i = 0i32;
        while i < self.ram.ri32(s3 + 0x2c) - 1 {
            let s7 = (i * 6) as u32;
            let f21 = f22 * i as f32;
            for fp in 0..6u32 {
                let mut a = (f23 - (f21 + f24 * fp as f32)) as i32;
                if a < 0 {
                    a = 0;
                }
                let alpha = (f20 * a as f32) as i32;
                let s5 = (self.ram.r32(s3 + 0x3c) & 0x00ff_ffff) | ((alpha as u32) << 24);
                if s4 != 0 {
                    let s0 = s7 + fp + 1;
                    if a1 != 0 {
                        ev(self, s0, 0x28, 0x38, pb + s4 * 16);
                        ev(self, s0, 0x24, 0x34, pa + s4 * 16);
                        self.ram.w32(pc + s4 * 4, s5);
                        s4 += 1;
                    } else {
                        ev(self, s0, 0x24, 0x34, pa + s4 * 16);
                        ev(self, s0, 0x28, 0x38, pa + s4 * 16 + 0x10);
                        self.ram.w32(pc + (s4 + 1) * 4, s5);
                        self.ram.w32(pc + s4 * 4, s5);
                        s4 += 2;
                    }
                } else if a1 != 0 {
                    let s0 = s7 + fp;
                    ev(self, s0, 0x28, 0x38, pb + s4 * 16 + 0x10);
                    ev(self, s0, 0x24, 0x34, pa + s4 * 16 + 0x10);
                    let (x, y) = (self.ram.rv4(pb + s4 * 16 + 0x10), self.ram.rv4(pa + s4 * 16 + 0x10));
                    let mid: [f32; 4] = std::array::from_fn(|k| (x[k] + y[k]) * 0.5);
                    self.ram.wv4(pa + s4 * 16, mid);
                    let s0 = s7 + fp + 1;
                    ev(self, s0, 0x28, 0x38, pb + s4 * 16 + 0x20);
                    ev(self, s0, 0x24, 0x34, pa + s4 * 16 + 0x20);
                    for k in 0..3 {
                        self.ram.w32(pc + (s4 + 2 - k) * 4, s5);
                    }
                    s4 += 3;
                } else {
                    let s0 = s7 + fp;
                    ev(self, s0, 0x24, 0x34, pa + s4 * 16);
                    ev(self, s0, 0x28, 0x38, pa + s4 * 16 + 0x10);
                    ev(self, s0 + 1, 0x24, 0x34, pa + s4 * 16 + 0x20);
                    ev(self, s0 + 1, 0x28, 0x38, pa + s4 * 16 + 0x30);
                    for k in 0..4 {
                        self.ram.w32(pc + (s4 + 3 - k) * 4, s5);
                    }
                    s4 += 4;
                }
            }
            i += 1;
        }
        if a1 != 0 {
            let first = s4.wrapping_sub(1);
            let mut s7 = first as i32;
            while s7 > 0 {
                self.ram.copy(pa + s4 * 16, pb + (s7 as u32) * 16, 16);
                let c = self.ram.r32(pc + (s7 as u32) * 4);
                self.ram.w32(pc + s4 * 4, c);
                s7 -= 1;
                s4 += 1;
            }
            let colour = self.ram.r32(pc.wrapping_add(first << 2));
            self.f_17f27c(0, pa, s4, colour, pc, s3);
        } else {
            self.f_17eff0(0, pa, s4, pc);
        }
        self.f_11c2d8();
        frame_leave(&mut self.ram, sp, 0x4810);
    }

    /// The trail's projected vertices (0x17acc0 / 0x17ad14, the view x projection 0x1f4590 in the VU0's vf1..vf4):
    /// the n points at `pts`, their Z offset by the flags' upper word x 16 (flag 0x100: that Z alone), each with its
    /// ADC (not drawn: clipped, or one of the two before was), the clip history starting at `hist`.
    fn trail_vertices(&mut self, a0: u64, pts: u32, n: u32, mut hist: u32) -> Vec<([i32; 4], bool)> {
        let vp = self.m4(0x001f_4590);
        self.vu0_set_matrix(&vp);
        let dz = ((a0 >> 32) as i32).wrapping_mul(16);
        let mut out = Vec::new();
        for k in 0..n {
            let (mut o, flags) = self.vu0_vertex(&vp, self.ram.rv4(pts + 16 * k));
            o[2] = if a0 & 0x100 == 0 { dz.wrapping_add(o[2]) } else { dz };
            let adc = flags != 0 || hist & 0xc0c0 != 0;
            hist = ((hist << 8) | flags) & 0xffff;
            out.push((o, adc));
        }
        out
    }

    /// A Gouraud triangle of the trail as a Draw2d whose fourth corner repeats the third; the draw list has one
    /// colour a quad, so the three corners' colours are averaged (the GS interpolates them).
    pub(super) fn trail_triangle(&mut self, prim: u32, v: [&[i32; 4]; 3], c: [u32; 3]) {
        let px = |o: &[i32; 4]| [o[0] as f32 / 16.0, o[1] as f32 / 16.0];
        let (p0, p1, p2) = (px(v[0]), px(v[1]), px(v[2]));
        let rgba: [u8; 4] = std::array::from_fn(|k| (c.iter().map(|w| (w >> (8 * k)) & 0xff).sum::<u32>() / 3) as u8);
        // each corner its own colour (the GS's Gouraud shading)
        let corner = |w: u32| w.to_le_bytes();
        let shade = Some([corner(c[0]), corner(c[1]), corner(c[2]), corner(c[2])]);
        let z = v.iter().map(|o| (o[2] >> 4) as u32 & 0xff_ffff).max().unwrap_or(0);
        self.draws.push(super::super::draw::Draw2d {
            shade,
            xy: [p0, p1, p2, p2],
            uv: [[0.0; 2]; 4],
            tex: None,
            rgba,
            tex_alpha: false,
            z,
            prim,
            alpha: self.gs_alpha,
            halved: self.ram.r8(0x001f_420f) == 0,
        });
    }

    /// 0x17eff0: a Gouraud triangle strip (PRIM the PRIM bits | 0xc) of the a2 points at a1 projected (a0: the
    /// flags, Z offset in the upper word), the colours the words at a3 (one a point); a triangle drawn where its
    /// last point's ADC is clear. The packet itself (the GIF tag, its REGLIST) is left out (`bgfx`).
    pub(crate) fn f_17eff0(&mut self, a0: u64, a1: u32, a2: u32, a3: u32) {
        let prim = self.ram.r32(0x001f_4e10) | 0xc;
        let n = if (a2 as i32) > 0 { a2 } else { 0 };
        let verts = self.trail_vertices(a0, a1, n, 0);
        for k in 2..verts.len() {
            if verts[k].1 {
                continue;
            }
            let c = [k - 2, k - 1, k].map(|i| self.ram.r32(a3 + 4 * i as u32));
            let (v0, v1, v2) = (verts[k - 2].0, verts[k - 1].0, verts[k].0);
            self.trail_triangle(prim, [&v0, &v1, &v2], c);
        }
    }

    /// 0x17f27c: a Gouraud triangle fan (PRIM the PRIM bits | 0xd) of the a2 points at a1 projected (a0 as
    /// 0x17eff0's), the first point's colour a3, the others' the words at a4 (t0) from index 1; the clip history
    /// starts from the caller's s3 (a5: the program does not set it). A triangle (first, previous, this) is drawn
    /// where this point's ADC is clear.
    pub(crate) fn f_17f27c(&mut self, a0: u64, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) {
        let prim = self.ram.r32(0x001f_4e10) | 0xd;
        let n = if (a2 as i32) > 0 { a2 } else { 0 };
        let verts = self.trail_vertices(a0, a1, n, a5);
        for k in 2..verts.len() {
            if verts[k].1 {
                continue;
            }
            let col = |s: &Self, i: usize| if i == 0 { a3 } else { s.ram.r32(a4 + 4 * i as u32) };
            let c = [col(self, 0), col(self, k - 1), col(self, k)];
            let (v0, v1, v2) = (verts[0].0, verts[k - 1].0, verts[k].0);
            self.trail_triangle(prim, [&v0, &v1, &v2], c);
        }
    }

    /// 0x1b8084: the NOW LOADING screen's task (the select starts it, 1f.0d mode 2): state 0 the colour state reset
    /// (0x11e4c4: q -1, alpha -1 kept), its draw-state task 0x1b7f60 (priority 0x18, its handle at 0x20dff4), the
    /// texture set `isshiki/loading` (0x17298c, flag 0x10) and its sprite (0x1ae69c from the record 0x1f8a18 at the
    /// spawn vectors 0x1f4070 = (320, 304, *0x20c36c, 1), scale (1, 1, 0, 1)); 4 frames in state 1, then state 2
    /// ends it; message 1 (or state 0xf0) ends the sprite and the draw-state task, then itself.
    pub(crate) fn f_1b8084(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 == 0 {
                return 0;
            }
            self.ram.w32(a0, 0xf0);
            return 1;
        }
        let state = self.ram.ri32(a0);
        match state {
            0 => {
                self.f_11e4c4(0, 0, 0, u32::MAX, -1.0);
                let t = self.f_1248ac(0x18, 0x001b_7f60, 4);
                self.ram.w32(0x0020_dff4, t);
                self.ram.w32(t, 0);
                self.ram.w32(a0 + 0xc, 0);
                let set = self.f_17298c(0x0020_6e40, 0x10);
                self.ram.w32(a0 + 8, set);
                let v = 0x001f_4070u32;
                self.ram.wf32(v, 320.0);
                self.ram.wf32(v + 4, 304.0);
                self.ram.w32(v + 8, self.ram.r32(0x0020_c36c));
                self.ram.wf32(v + 0xc, 1.0);
                self.ram.wf32(v + 0x10, 1.0);
                self.ram.wf32(v + 0x14, 1.0);
                self.ram.w32(v + 0x18, 0);
                self.ram.wf32(v + 0x1c, 1.0);
                let s = self.f_1ae69c(0x001f_8a18, self.ram.r32(a0 + 8), 0, 0, v, v + 0x10, 0);
                self.ram.w32(a0 + 0xc, s);
                self.ram.w32(a0, 1);
                self.ram.w32(a0 + 4, 4);
            }
            1 => {
                if self.ram.r32(a0 + 4) == 0 {
                    self.ram.w32(a0, 2);
                } else {
                    self.ram.w32(a0 + 4, self.ram.r32(a0 + 4).wrapping_sub(1));
                }
            }
            2 | 0xf0 => {
                self.ram.w32(self.ram.r32(a0 + 0xc), 0xf0);
                self.ram.w32(self.ram.r32(0x0020_dff4), 0xf0);
                self.ram.w32(a0, 0xf1);
                self.f_1254ac(a0);
            }
            0xf1 => self.f_1254ac(a0),
            _ => {}
        }
        0
    }

    /// 0x1b7f60: the NOW LOADING screen's draw state, each frame: state 0 sets the 2D state (PRIM bits 0x111738
    /// (0, 1, 0), blend 0x11176c(0, 0), FBA 0x1129bc(0), TEXA 0x112c74(0x80, 0x80), 0x11320c(0), flushed) once; then
    /// every frame blend 5, the alpha test (0x11, 7), PRIM bits (0, 1, 0), 0x11320c(0); message 1 / 0xf0 ends it.
    pub(crate) fn f_1b7f60(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 != 0 {
                self.ram.w32(a0, 0xf0);
                return 1;
            }
            return 0;
        }
        match self.ram.ri32(a0) {
            0 => {
                self.f_111738(0, 1, 0);
                self.f_11176c(0, 0);
                self.f_1129bc(0);
                self.f_112c74(0x80, 0x80);
                self.f_11320c(0);
                self.f_11c2d8();
                self.ram.w32(a0, 1);
            }
            1 => {
                self.f_11176c(0, 5);
                self.f_111e68(0x11, 7, 0, 0);
                self.f_111738(0, 1, 0);
                self.f_11320c(0);
                self.f_11c2d8();
            }
            0xf0 => {
                self.ram.w32(a0, 0xf1);
                self.f_1254ac(a0);
            }
            0xf1 => self.f_1254ac(a0),
            _ => {}
        }
        0
    }
}
