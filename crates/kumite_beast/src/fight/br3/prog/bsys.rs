//! The PS2 game's code at 0x148000..0x200000, ported (engine addition): see `prog` for the conventions.
//!
//! Subsystems here:
//! - 0x166aec..0x169008: the scripts' debug editors (op 27 / 28): an attack's touch box, its timing and power, the
//!   camera's angles and moves, a reversal's numbers, edited live with the pad and printed on the debug screen.
//! - 0x170dc0 / 0x170fa0: a camera eye orbiting its target (two angles, a distance) into the eye's position.
//! - 0x17a040 / 0x17a508: debug markers drawn on screen (a model's axes as four dots, a shadow's bars).
//! - 0x18a124..0x18e568: the model's effect parts (op 1a): per-part effect records (0x70 bytes each, at model
//!   object +0x18) set up, flagged, chained and their random wobble seeded, and their particle lists built.
//! - 0x1c467c..0x1c4f14: the sound driver's front end (sound banks loaded, sound commands sent to the IOP).
//! - 0x1d55c0: the file system's open (the IOP file server's request).
//! - 0x1d7a20..0x1d7c50: matrix helpers (a basis from three vectors, a projection onto a plane, a matrix from rows).
//! - 0x1ebfc4: the C library's strcat.
//!
//! State: none (the game's memory). The program's stack locals that it hands to other functions by address live in
//! a scratch area above the pool (`FRAME`), one frame per function.

#![allow(clippy::too_many_arguments, clippy::collapsible_if, clippy::collapsible_else_if)]

use super::super::Machine;

/// The stack frames of this file's functions (the program's own stack locals whose address is passed on), above the
/// pool: 0x400 bytes each.
const FRAME: u32 = 0x01ee_c000;
const FRAME_166AEC: u32 = FRAME;
const FRAME_166EA0: u32 = FRAME + 0x400;
const FRAME_1675E0: u32 = FRAME + 0x800;
const FRAME_16797C: u32 = FRAME + 0xc00;
const FRAME_CAM_ROT: u32 = FRAME + 0x1000;
const FRAME_SHORTS: u32 = FRAME + 0x1400;
const FRAME_17A040: u32 = FRAME + 0x1800;
const FRAME_17A508: u32 = FRAME + 0x1c00;
const FRAME_1C467C: u32 = FRAME + 0x2000;
const FRAME_1C4878: u32 = FRAME + 0x2400;
const FRAME_1D7A20: u32 = FRAME + 0x2800;

/// The pads' merged masks (`SYSTEM_VARIABLES[3]`): +0xa held, +0xc pressed, +0x10 repeated.
const PAD_HELD: u32 = 0x001f_4d3a;
const PAD_PRESSED: u32 = 0x001f_4d3c;
const PAD_REPEAT: u32 = 0x001f_4d40;

/// The debug print's formats (the program's small data).
const FMT_D: u32 = 0x0020_d1d8;
const FMT_SEP: u32 = 0x0020_d218;
const FMT_F: u32 = 0x0020_d210;
const FMT_END: u32 = 0x0020_d200;

/// A 1/256 unit (a touch box's fixed point) as a percentage, rounded half away from zero (0x166aec's start).
fn lcm_round(v: i16) -> i32 {
    let x = v as i32 as f32 * 100.0 * 0.003_906_25;
    let x = if 0.0 < x { x + 0.5 } else { v as i32 as f32 * 100.0 * 0.003_906_25 - 0.5 };
    x as i32
}

/// A percentage back in 1/256 units (`(v << 8) / 100`).
fn lcm_back(v: i32) -> i32 {
    v.wrapping_shl(8) / 100
}

/// A signed division by 16 rounding toward zero (`(v < 0 ? v + 15 : v) >> 4`).
fn div16(v: i32) -> i32 {
    (if v < 0 { v.wrapping_add(15) } else { v }) >> 4
}

/// The VU0's matrix x vector (`VMULAx / VMADDAy / VMADDAz / VMADDw`): rows at `m`, `m + 0x10`, ...
fn mat_vec(r: &[[f32; 4]; 4], v: [f32; 4]) -> [f32; 4] {
    let mut o = [0.0; 4];
    for i in 0..4 {
        o[i] = r[0][i] * v[0] + r[1][i] * v[1] + r[2][i] * v[2] + r[3][i] * v[3];
    }
    o
}

impl Machine {
    fn bsys_rows(&self, m: u32) -> [[f32; 4]; 4] {
        [self.ram.rv4(m), self.ram.rv4(m + 0x10), self.ram.rv4(m + 0x20), self.ram.rv4(m + 0x30)]
    }

    /// The debug print's colour (0x10fc88): yellow (the selection) or white.
    fn bsys_debug_colour(&mut self, yellow: bool) {
        if yellow {
            self.f_10fc88(0xff, 0xff, 0, 0x80);
        } else {
            self.f_10fc88(0xff, 0xff, 0xff, 0x80);
        }
    }

    /// The script owner's debug editor switch at 0x166078 (anm) for the script context `ctx`.
    fn bsys_edit_on_anm(&mut self, ctx: u32) -> bool {
        let owner = self.ram.r32(ctx + 0x10);
        let a = self.ram.r32(owner + 0x38);
        self.f_166078(a) != 0
    }

    /// The script owner's debug editor switch at 0x1660d0 (cam) for the script context `ctx`.
    fn bsys_edit_on_cam(&mut self, ctx: u32) -> bool {
        let owner = self.ram.r32(ctx + 0x10);
        let a = self.ram.r32(owner + 0x38);
        self.f_1660d0(a) != 0
    }

    /// 0x166aec: the debug editor of an attack's touch box size (`anm_atktouch`, op 27/28): the two values at
    /// ip + 4 (count) and ip + 6 (1/256 units shown as percent) printed, queued or edited live with the pad.
    pub(crate) fn f_166aec(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a1;
        let s3 = a2;
        let sp = FRAME_166AEC;
        if !self.bsys_edit_on_anm(a0) {
            return;
        }
        let mut s0 = lcm_round(self.ram.ri16(s3 + 6));
        let mut s1 = self.ram.ri16(s3 + 4) as i32;
        if self.f_16622c() != 0 {
            self.f_1ebd30(sp, 0x0020_1ce8, [s1 as u32, s0 as u32, 0, 0, 0, 0]);
            self.f_166548(sp);
            return;
        }
        let s2 = self.f_166944(s3);
        if s2 != 0 {
            if (s2 as i32) > 0 {
                self.f_1ebd30(sp, 0x0020_1d08, [s1 as u32, s0 as u32, 0, 0, 0, 0]);
                self.f_1669c0(s2.wrapping_sub(1), sp);
            }
            return;
        }
        let mut s5 = false;
        let (s7, s6) = (s1, s0);
        let s2 = self.f_16610c(s3);
        while self.f_16658c() != 0 {
            self.f_16639c(8, 0x60);
            if self.ram.r16(PAD_HELD) & 0x20 != 0 {
                let v1 = self.ram.r16(PAD_REPEAT);
                if v1 & 0xa000 != 0 {
                    if v1 & 0x8000 != 0 {
                        if !s5 {
                            s1 = s1.wrapping_sub(1);
                        } else {
                            s0 = s0.wrapping_sub(1);
                        }
                    } else if !s5 {
                        s1 = s1.wrapping_add(1);
                    } else {
                        s0 = s0.wrapping_add(1);
                    }
                    self.ram.w32(s3 + 4, (lcm_back(s0) << 16) as u32 | (s1 as u32 & 0xffff));
                    self.f_166014(s2, 1);
                }
            } else if self.ram.r16(PAD_PRESSED) & 0xa000 != 0 {
                s5 = !s5;
            } else if self.ram.r16(PAD_PRESSED) & 0x10 != 0 {
                s1 = s7;
                s0 = s6;
                self.ram.w32(s3 + 4, (lcm_back(s6) << 16) as u32 | (s1 as u32 & 0xffff));
                self.f_166034(s2, 1);
            }
            if self.f_16605c(s2, 1) != 0 {
                self.f_10feb0(0x0020_1d28);
            } else {
                self.f_10feb0(0x0020_1d48);
            }
            self.f_10feb0(0x0020_1d68);
            if s5 {
                self.bsys_debug_colour(false);
                self.f_10feb0(0x0020_d1d0);
                self.bsys_debug_colour(true);
                self.f_10feb0(FMT_D);
                self.bsys_debug_colour(false);
                self.f_10feb0(0x0020_d1e0);
            } else {
                self.bsys_debug_colour(true);
                self.f_10feb0(FMT_D);
                self.bsys_debug_colour(false);
                self.f_10feb0(0x0020_1d78);
            }
            self.f_166410();
            self.f_11e788();
        }
    }

    /// 0x166ea0: the debug editor of an attack's touch box offset (`anm_atktouchofs`, op 27/28): the five values at
    /// ip + 4 (a count, then four 1/256 units shown as percent) printed, queued or edited with a cursor.
    pub(crate) fn f_166ea0(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a1;
        let s2 = a2;
        let sp = FRAME_166EA0;
        if !self.bsys_edit_on_anm(a0) {
            return;
        }
        let mut cur = [0i32; 5];
        cur[0] = self.ram.ri16(s2 + 4) as i32;
        cur[1] = lcm_round(self.ram.ri16(s2 + 6));
        cur[2] = lcm_round(self.ram.ri16(s2 + 8));
        cur[3] = lcm_round(self.ram.ri16(s2 + 0xa));
        cur[4] = lcm_round(self.ram.ri16(s2 + 0xc));
        let args = |c: &[i32; 5]| [c[0] as u32, c[1] as u32, c[2] as u32, c[3] as u32, c[4] as u32, 0];
        if self.f_16622c() != 0 {
            self.f_1ebd30(sp + 0x40, 0x0020_1d88, args(&cur));
            self.f_166548(sp + 0x40);
            return;
        }
        let s5 = self.f_166944(s2);
        let mut s3: i32 = 0;
        if s5 != 0 {
            if (s5 as i32) > 0 {
                self.f_1ebd30(sp + 0x40, 0x0020_1dc0, args(&cur));
                self.f_1669c0(s5.wrapping_sub(1), sp + 0x40);
            }
            return;
        }
        let saved = cur;
        let s5 = self.f_16610c(s2);
        let store = |m: &mut Machine, c: &[i32; 5]| {
            m.ram.w32(s2 + 4, (lcm_back(c[1]) << 16) as u32 | (c[0] as u32 & 0xffff));
            m.ram.w32(s2 + 8, (lcm_back(c[3]) << 16) as u32 | (lcm_back(c[2]) as u32 & 0xffff));
            m.ram.w32(s2 + 0xc, lcm_back(c[4]) as u32 & 0xffff);
        };
        while self.f_16658c() != 0 {
            self.f_16639c(8, 0x60);
            if self.ram.r16(PAD_HELD) & 0x20 != 0 {
                let v1 = self.ram.r16(PAD_REPEAT);
                if v1 & 0xa000 != 0 {
                    let k = s3 as usize;
                    if v1 & 0x8000 != 0 {
                        cur[k] = cur[k].wrapping_sub(1);
                    } else {
                        cur[k] = cur[k].wrapping_add(1);
                    }
                    store(self, &cur);
                    self.f_166014(s5, 1);
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x8000 != 0 {
                s3 -= 1;
                if s3 < 0 {
                    s3 = 4;
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x2000 != 0 {
                s3 += 1;
                if s3 >= 5 {
                    s3 = 0;
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x10 != 0 {
                cur = saved;
                store(self, &cur);
                self.f_166034(s5, 1);
            }
            if self.f_16605c(s5, 1) != 0 {
                self.f_10feb0(0x0020_1df8);
            } else {
                self.f_10feb0(0x0020_1e30);
            }
            self.f_10feb0(0x0020_1e68);
            for i in 0..5 {
                self.bsys_debug_colour(i == s3);
                self.f_10feb0(FMT_D);
                self.bsys_debug_colour(false);
                if i == 4 {
                    self.f_10feb0(0x0020_d1e0);
                } else if i == 0 {
                    self.f_10feb0(0x0020_d1f0);
                } else {
                    self.f_10feb0(0x0020_d1e8);
                }
            }
            self.f_166410();
            self.f_11e788();
        }
    }

    /// 0x1675e0: the debug editor of an attack's timing (`anm_atktime` / `anm_atktimeNext` by the byte at ip + 2):
    /// the two frame numbers at ip + 4 / ip + 6 (shown from 1) printed, queued or edited live.
    pub(crate) fn f_1675e0(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a1;
        let s3 = a2;
        let sp = FRAME_1675E0;
        if !self.bsys_edit_on_anm(a0) {
            return;
        }
        let s4 = self.ram.ri8(s3 + 2) as i32;
        let mut s1 = (self.ram.ri16(s3 + 4) as i32).wrapping_add(1);
        let mut s0 = (self.ram.ri16(s3 + 6) as i32).wrapping_add(1);
        if self.f_16622c() != 0 {
            if s4 == 0 {
                self.f_1ebd30(sp, 0x0020_1e80, [s1 as u32, s0 as u32, 0, 0, 0, 0]);
            } else if s4 == 1 {
                self.f_1ebd30(sp, 0x0020_1e98, [s1 as u32, s0 as u32, 0, 0, 0, 0]);
            }
            self.f_166548(sp);
            return;
        }
        let s2 = self.f_166944(s3);
        if s2 != 0 {
            if (s2 as i32) > 0 {
                if s4 == 0 {
                    self.f_1ebd30(sp, 0x0020_1eb0, [s1 as u32, s0 as u32, 0, 0, 0, 0]);
                } else if s4 == 1 {
                    self.f_1ebd30(sp, 0x0020_1ec8, [s1 as u32, s0 as u32, 0, 0, 0, 0]);
                }
                self.f_1669c0(s2.wrapping_sub(1), sp);
            }
            return;
        }
        let mut s5 = false;
        let (s7, s6) = (s1, s0);
        let s2 = self.f_16610c(s3);
        while self.f_16658c() != 0 {
            self.f_16639c(8, 0x60);
            if self.ram.r16(PAD_HELD) & 0x20 != 0 {
                let v1 = self.ram.r16(PAD_REPEAT);
                if v1 & 0xa000 != 0 {
                    if v1 & 0x8000 != 0 {
                        if !s5 {
                            s1 = s1.wrapping_sub(1);
                        } else {
                            s0 = s0.wrapping_sub(1);
                        }
                    } else if !s5 {
                        s1 = s1.wrapping_add(1);
                    } else {
                        s0 = s0.wrapping_add(1);
                    }
                    self.ram.w32(s3 + 4, (s0 << 16) as u32 | (s1 as u32 & 0xffff));
                    self.f_166014(s2, 1);
                }
            } else if self.ram.r16(PAD_PRESSED) & 0xa000 != 0 {
                s5 = !s5;
            } else if self.ram.r16(PAD_PRESSED) & 0x10 != 0 {
                s1 = s7;
                s0 = s6;
                self.ram.w32(s3 + 4, (s6 << 16) as u32 | (s1 as u32 & 0xffff));
                self.f_166034(s2, 1);
            }
            if self.f_16605c(s2, 1) != 0 {
                self.f_10feb0(0x0020_1ee8);
            } else {
                self.f_10feb0(0x0020_1f00);
            }
            if s4 == 0 {
                self.f_10feb0(0x0020_1f18);
            } else if s4 == 1 {
                self.f_10feb0(0x0020_1f30);
            }
            if s5 {
                self.bsys_debug_colour(false);
                self.f_10feb0(0x0020_d1f8);
                self.bsys_debug_colour(true);
                self.f_10feb0(FMT_D);
                self.bsys_debug_colour(false);
                self.f_10feb0(FMT_END);
            } else {
                self.bsys_debug_colour(true);
                self.f_10feb0(FMT_D);
                self.bsys_debug_colour(false);
                self.f_10feb0(0x0020_d208);
            }
            self.f_166410();
            self.f_11e788();
        }
    }

    /// 0x16797c: the debug editor of an attack's power (`anm_atkpow` / `atkpow2` / `atkaddpowG` / `atkaddpow` /
    /// `atkpow3` by the byte at ip + 2): the values at ip + 4 / ip + 6 (shown from 1) printed, queued or edited live.
    pub(crate) fn f_16797c(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a1;
        let s4 = a2;
        let sp = FRAME_16797C;
        if !self.bsys_edit_on_anm(a0) {
            return;
        }
        let s2 = self.ram.ri8(s4 + 2) as i32;
        let mut s0 = (self.ram.ri16(s4 + 4) as i32).wrapping_add(1);
        let mut s1 = (self.ram.ri16(s4 + 6) as i32).wrapping_add(1);
        let one = |v: i32| [v as u32, 0, 0, 0, 0, 0];
        if self.f_16622c() != 0 {
            match s2 {
                1 => {
                    self.f_1ebd30(sp, 0x0020_1f70, one(s0));
                }
                0 => {
                    if s0 == s1 {
                        self.f_1ebd30(sp, 0x0020_1f48, one(s0));
                    } else {
                        self.f_1ebd30(sp, 0x0020_1f58, [s0 as u32, s1 as u32, 0, 0, 0, 0]);
                    }
                }
                2 => {
                    self.f_1ebd30(sp, 0x0020_1f88, one(s0));
                }
                3 => {
                    self.f_1ebd30(sp, 0x0020_1fa0, one(s0));
                }
                _ => {}
            }
            self.f_166548(sp);
            return;
        }
        let s3 = self.f_166944(s4);
        if s3 != 0 {
            if (s3 as i32) > 0 {
                match s2 {
                    1 => {
                        self.f_1ebd30(sp, 0x0020_1fe8, one(s0));
                    }
                    0 => {
                        if s0 == s1 {
                            self.f_1ebd30(sp, 0x0020_1fb8, one(s0));
                        } else {
                            self.f_1ebd30(sp, 0x0020_1fd0, [s0 as u32, s1 as u32, 0, 0, 0, 0]);
                        }
                    }
                    2 => {
                        self.f_1ebd30(sp, 0x0020_2000, one(s0));
                    }
                    3 => {
                        self.f_1ebd30(sp, 0x0020_2018, one(s0));
                    }
                    _ => {}
                }
                self.f_1669c0(s3.wrapping_sub(1), sp);
            }
            return;
        }
        let mut s6 = false;
        let saved = s0;
        let fp = s1;
        let s3 = self.f_16610c(s4);
        while self.f_16658c() != 0 {
            self.f_16639c(8, 0x60);
            if self.ram.r16(PAD_PRESSED) & 0x10 != 0 {
                s0 = saved;
                s1 = fp;
                self.ram.w32(s4 + 4, (fp << 16) as u32 | (s0 as u32 & 0xffff));
                self.f_166034(s3, 1);
            } else if s2 == 0 && saved != fp && self.ram.r16(PAD_HELD) & 0x20 == 0 {
                if self.ram.r16(PAD_PRESSED) & 0xa000 != 0 {
                    s6 = !s6;
                }
            } else {
                let v1 = self.ram.r16(PAD_REPEAT);
                if v1 & 0xa000 != 0 {
                    if v1 & 0x8000 != 0 {
                        if !s6 {
                            s0 = s0.wrapping_sub(1);
                        } else {
                            s1 = s1.wrapping_sub(1);
                        }
                    } else if !s6 {
                        s0 = s0.wrapping_add(1);
                    } else {
                        s1 = s1.wrapping_add(1);
                    }
                    self.ram.w32(s4 + 4, (s1 << 16) as u32 | (s0 as u32 & 0xffff));
                    self.f_166014(s3, 1);
                }
            }
            // the label then the one value in yellow (0x167e44)
            let single = |m: &mut Machine, label: u32| {
                m.f_10feb0(label);
                m.bsys_debug_colour(true);
                m.f_10feb0(FMT_D);
                m.bsys_debug_colour(false);
                m.f_10feb0(FMT_END);
            };
            match s2 {
                1 => {
                    if self.f_16605c(s3, 1) != 0 {
                        self.f_10feb0(0x0020_20a0);
                    } else {
                        self.f_10feb0(0x0020_20b8);
                    }
                    single(self, 0x0020_20d0);
                }
                0 => {
                    if saved == fp {
                        if self.f_16605c(s3, 1) != 0 {
                            self.f_10feb0(0x0020_2030);
                        } else {
                            self.f_10feb0(0x0020_2040);
                        }
                        single(self, 0x0020_2050);
                    } else {
                        if self.f_16605c(s3, 1) != 0 {
                            self.f_10feb0(0x0020_2060);
                        } else {
                            self.f_10feb0(0x0020_2078);
                        }
                        self.f_10feb0(0x0020_2090);
                        if s6 {
                            self.bsys_debug_colour(false);
                            self.f_10feb0(0x0020_d1f8);
                            self.bsys_debug_colour(true);
                            self.f_10feb0(FMT_D);
                            self.bsys_debug_colour(false);
                            self.f_10feb0(FMT_END);
                        } else {
                            self.bsys_debug_colour(true);
                            self.f_10feb0(FMT_D);
                            self.bsys_debug_colour(false);
                            self.f_10feb0(0x0020_d208);
                        }
                    }
                }
                2 => {
                    if self.f_16605c(s3, 1) != 0 {
                        self.f_10feb0(0x0020_20e0);
                    } else {
                        self.f_10feb0(0x0020_20f8);
                    }
                    single(self, 0x0020_2110);
                }
                3 => {
                    if self.f_16605c(s3, 1) != 0 {
                        self.f_10feb0(0x0020_2120);
                    } else {
                        self.f_10feb0(0x0020_2138);
                    }
                    single(self, 0x0020_2150);
                }
                _ => {}
            }
            self.f_166410();
            self.f_11e788();
        }
    }

    /// The camera angle editors' body (0x167f60 / 0x16839c): the three floats of the instruction's operand printed,
    /// queued or edited with a cursor by steps of 1. `strs`: the formats (shown now, queued, the editor's label).
    fn bsys_cam_rot_editor(&mut self, ctx: u32, regs: u32, ip: u32, strs: [u32; 3]) {
        let sp = FRAME_CAM_ROT;
        if !self.bsys_edit_on_cam(ctx) {
            return;
        }
        let (s5, next) = self.operand1(ctx, regs, ip);
        self.ram.w32(sp + 0xa0, next);
        let dbl = |m: &mut Machine, k: u32| m.f_1ea918(m.ram.rf32(s5 + k));
        if self.f_16622c() != 0 {
            let (x, y, z) = (dbl(self, 0), dbl(self, 4), dbl(self, 8));
            // the doubles go in 64-bit registers: the formatter takes words (its %f is not supported)
            self.f_1ebd30(sp + 0x20, strs[0], [x as u32, y as u32, z as u32, 0, 0, 0]);
            self.f_166548(sp + 0x20);
            return;
        }
        let s6 = self.f_166944(s5);
        if s6 != 0 {
            if (s6 as i32) > 0 {
                let (x, y, z) = (dbl(self, 0), dbl(self, 4), dbl(self, 8));
                self.f_1ebd30(sp + 0x20, strs[1], [x as u32, y as u32, z as u32, 0, 0, 0]);
                self.f_1669c0(s6.wrapping_sub(1), sp + 0x20);
            }
            return;
        }
        let mut s2: i32 = 0;
        let mut cur = [0f32; 3];
        for (i, c) in cur.iter_mut().enumerate() {
            *c = self.ram.rf32(s5 + 4 * i as u32);
        }
        let saved = cur;
        let s6 = self.f_16610c(s5);
        let f20 = 1.0f32;
        while self.f_16658c() != 0 {
            self.f_16639c(8, 0x60);
            if self.ram.r16(PAD_HELD) & 0x20 != 0 {
                let v1 = self.ram.r16(PAD_REPEAT);
                if v1 & 0xa000 != 0 {
                    let k = s2 as usize;
                    if v1 & 0x8000 != 0 {
                        cur[k] -= f20;
                    } else {
                        cur[k] += f20;
                    }
                    for (i, c) in cur.iter().enumerate() {
                        self.ram.wf32(s5 + 4 * i as u32, *c);
                    }
                    self.f_166014(s6, 1);
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x8000 != 0 {
                s2 -= 1;
                if s2 < 0 {
                    s2 = 2;
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x2000 != 0 {
                s2 += 1;
                if s2 >= 3 {
                    s2 = 0;
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x10 != 0 {
                for i in 0..3 {
                    cur[i] = saved[i];
                    self.ram.wf32(s5 + 4 * i as u32, saved[i]);
                }
                self.f_166034(s6, 1);
            }
            if self.f_16605c(s6, 1) != 0 {
                self.f_10feb0(0x0020_21b0);
            } else {
                self.f_10feb0(0x0020_21c8);
            }
            for (i, v) in saved.iter().enumerate() {
                self.f_1ea918(*v);
                self.f_10feb0(FMT_F);
                if i != 2 {
                    self.f_10feb0(FMT_SEP);
                }
            }
            self.f_10feb0(FMT_END);
            self.f_10feb0(strs[2]);
            for (i, v) in cur.iter().enumerate() {
                self.bsys_debug_colour(i as i32 == s2);
                self.f_1ea918(*v);
                self.f_10feb0(FMT_F);
                self.bsys_debug_colour(false);
                if i != 2 {
                    self.f_10feb0(FMT_SEP);
                }
            }
            self.f_10feb0(FMT_END);
            self.f_166410();
            self.f_11e788();
        }
    }

    /// 0x167f60: the debug editor of the camera's eye angles (`cam_setCAMROTI`, op 27/28): three floats.
    pub(crate) fn f_167f60(&mut self, a0: u32, a1: u32, a2: u32) {
        self.bsys_cam_rot_editor(a0, a1, a2, [0x0020_2160, 0x0020_2188, 0x0020_21e0]);
    }

    /// 0x16839c: the debug editor of the camera's target angles (`cam_setTARROTI`, op 27/28): three floats.
    pub(crate) fn f_16839c(&mut self, a0: u32, a1: u32, a2: u32) {
        self.bsys_cam_rot_editor(a0, a1, a2, [0x0020_21f8, 0x0020_2220, 0x0020_2248]);
    }

    /// The short vector editors' body (0x1687d4 / 0x168bf0 / 0x169008): `n` halfwords of the instruction's operand
    /// printed, queued or edited with a cursor. `cam`: the camera's editor switch (else the anm one); `strs`: the
    /// formats (shown now, queued, the header when changed / unchanged, the editor's label).
    fn bsys_shorts_editor(&mut self, ctx: u32, regs: u32, ip: u32, n: usize, cam: bool, strs: [u32; 5]) {
        let sp = FRAME_SHORTS;
        let on = if cam { self.bsys_edit_on_cam(ctx) } else { self.bsys_edit_on_anm(ctx) };
        if !on {
            return;
        }
        let (s4, next) = self.operand1(ctx, regs, ip);
        self.ram.w32(sp + 0xa0, next);
        let mut cur = [0i32; 4];
        for (i, c) in cur.iter_mut().enumerate().take(n) {
            *c = self.ram.ri16(s4 + 2 * i as u32) as i32;
        }
        let args = [cur[0] as u32, cur[1] as u32, cur[2] as u32, cur[3] as u32, 0, 0];
        if self.f_16622c() != 0 {
            self.f_1ebd30(sp + 0x20, strs[0], args);
            self.f_166548(sp + 0x20);
            return;
        }
        let s6 = self.f_166944(s4);
        if s6 != 0 {
            if (s6 as i32) > 0 {
                self.f_1ebd30(sp + 0x20, strs[1], args);
                self.f_1669c0(s6.wrapping_sub(1), sp + 0x20);
            }
            return;
        }
        let mut s5: i32 = 0;
        let saved = cur;
        let s6 = self.f_16610c(s4);
        let last = n as i32 - 1;
        let store = |m: &mut Machine, c: &[i32; 4]| {
            m.ram.w32(s4, (c[1] as u32 & 0xffff) << 16 | (c[0] as u32 & 0xffff));
            if n == 4 {
                m.ram.w32(s4 + 4, (c[3] as u32 & 0xffff) << 16 | (c[2] as u32 & 0xffff));
            }
        };
        while self.f_16658c() != 0 {
            self.f_16639c(8, 0x60);
            if self.ram.r16(PAD_HELD) & 0x20 != 0 {
                let v1 = self.ram.r16(PAD_REPEAT);
                if v1 & 0xa000 != 0 {
                    let k = s5 as usize;
                    if v1 & 0x8000 != 0 {
                        cur[k] = cur[k].wrapping_sub(1);
                    } else {
                        cur[k] = cur[k].wrapping_add(1);
                    }
                    store(self, &cur);
                    self.f_166014(s6, 1);
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x8000 != 0 {
                s5 -= 1;
                if s5 < 0 {
                    s5 = last;
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x2000 != 0 {
                s5 += 1;
                if s5 > last {
                    s5 = 0;
                }
            } else if self.ram.r16(PAD_PRESSED) & 0x10 != 0 {
                cur = saved;
                store(self, &cur);
                self.f_166034(s6, 1);
            }
            if self.f_16605c(s6, 1) != 0 {
                self.f_10feb0(strs[2]);
            } else {
                self.f_10feb0(strs[3]);
            }
            for i in 0..n as i32 {
                self.f_10feb0(FMT_D);
                if i != last {
                    self.f_10feb0(FMT_SEP);
                }
            }
            self.f_10feb0(FMT_END);
            self.f_10feb0(strs[4]);
            for i in 0..n as i32 {
                self.bsys_debug_colour(i == s5);
                self.f_10feb0(FMT_D);
                self.bsys_debug_colour(false);
                if i != last {
                    self.f_10feb0(FMT_SEP);
                }
            }
            self.f_10feb0(FMT_END);
            self.f_166410();
            self.f_11e788();
        }
    }

    /// 0x1687d4: the debug editor of the camera eye's move (`cam_moveCAMI`, op 27/28): four halfwords.
    pub(crate) fn f_1687d4(&mut self, a0: u32, a1: u32, a2: u32) {
        self.bsys_shorts_editor(a0, a1, a2, 4, true, [0x0020_2260, 0x0020_2288, 0x0020_22b0, 0x0020_22c8, 0x0020_22e0]);
    }

    /// 0x168bf0: the debug editor of the camera target's move (`cam_moveTARI`, op 27/28): four halfwords.
    pub(crate) fn f_168bf0(&mut self, a0: u32, a1: u32, a2: u32) {
        self.bsys_shorts_editor(a0, a1, a2, 4, true, [0x0020_22f8, 0x0020_2320, 0x0020_22b0, 0x0020_22c8, 0x0020_2348]);
    }

    /// 0x169008: the debug editor of a reversal's numbers (`act_reversal`, op 27/28): two halfwords.
    pub(crate) fn f_169008(&mut self, a0: u32, a1: u32, a2: u32) {
        self.bsys_shorts_editor(a0, a1, a2, 2, false, [0x0020_2360, 0x0020_2380, 0x0020_23a0, 0x0020_23b8, 0x0020_23d0]);
    }

    /// The orbit's body (0x170dc0 / 0x170fa0): the eye at a1 placed around the target a2 by the angles a3[0] (x),
    /// a3[1] (y) and the distance |eye - target| + a3[2] (`back`: - a3[2], the angles negated), at least f12, in the
    /// camera matrix a0's frame. Scratch: the matrix at 0x1f40b0, the vector at 0x1f4070.
    fn bsys_orbit(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32, back: bool) {
        let m = 0x001f_40b0;
        let v = 0x001f_4070;
        self.ram.wv4(m + 0x30, [0.0, 0.0, 0.0, 1.0]);
        self.ram.wv4(m + 0x20, [0.0, 0.0, 1.0, 0.0]);
        self.ram.wv4(m + 0x10, [0.0, 1.0, 0.0, 0.0]);
        self.ram.wv4(m, [1.0, 0.0, 0.0, 0.0]);
        let y = self.ram.rf32(a3 + 4);
        let y = if back { -y } else { y };
        self.f_121410(m, m, y as i32 as u32);
        let x = self.ram.rf32(a3);
        let x = if back { -x } else { x };
        self.f_1214cc(m, m, x as i32 as u32);
        let p = self.ram.rv4(a1);
        let q = self.ram.rv4(a2);
        let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let z = if back {
            let f = dist - self.ram.rf32(a3 + 8);
            if f < f12 { f12 } else { f }
        } else {
            let f = dist + self.ram.rf32(a3 + 8);
            -(if f < f12 { f12 } else { f })
        };
        self.ram.wv4(v, [0.0, 0.0, z, 1.0]);
        let r = mat_vec(&self.bsys_rows(m), self.ram.rv4(v));
        self.ram.wv4(v, r);
        // the camera matrix transposed (pextlw / pextuw / pcpyld / pcpyud)
        let c = self.bsys_rows(a0);
        for i in 0..4 {
            self.ram.wv4(m + 0x10 * i as u32, [c[0][i], c[1][i], c[2][i], c[3][i]]);
        }
        let r = mat_vec(&self.bsys_rows(m), self.ram.rv4(v));
        self.ram.wv4(v, r);
        self.ram.w32(v + 0xc, 0);
        let t = self.ram.rv4(a2);
        let o = self.ram.rv4(v);
        self.ram.wv4(a1, [t[0] + o[0], t[1] + o[1], t[2] + o[2], t[3] + o[3]]);
    }

    /// 0x170dc0: the camera's eye a1 orbiting its target a2: the angles a3[0], a3[1] and the distance (the current one
    /// plus a3[2], at least f12) in the camera matrix a0's frame.
    pub(crate) fn f_170dc0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
        self.bsys_orbit(a0, a1, a2, a3, f12, false);
    }

    /// 0x170fa0: the camera's eye a1 orbiting its target a2 the other way: the angles negated, the distance the
    /// current one minus a3[2] (at least f12), in the camera matrix a0's frame.
    pub(crate) fn f_170fa0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, f12: f32) {
        self.bsys_orbit(a0, a1, a2, a3, f12, true);
    }

    /// 0x17a040: a debug marker: four points around the matrix a0's origin (at height f12, radius f13, in its own
    /// frame) projected to the screen (0x17ac78) and drawn as 4 x 4 dots (red, blue, yellow, magenta).
    pub(crate) fn f_17a040(&mut self, a0: u32, f12: f32, f13: f32) {
        let sp = FRAME_17A040;
        let r = self.bsys_rows(a0);
        let c0 = [r[0][0], r[1][0], r[2][0], 0.0];
        let c1 = [r[0][1], r[1][1], r[2][1], 0.0];
        let c2 = [r[0][2], r[1][2], r[2][2], 0.0];
        let t = r[3];
        let mut it = [0.0f32; 4];
        for i in 0..3 {
            it[i] = 0.0 - (c0[i] * t[0] + c1[i] * t[1] + c2[i] * t[2]);
        }
        it[3] = t[3];
        self.ram.wv4(sp + 0x20, c0);
        self.ram.wv4(sp + 0x30, c1);
        self.ram.wv4(sp + 0x40, c2);
        self.ram.wv4(sp + 0x50, it);
        let points = [
            ([0.0, f12, f13, 1.0], 0x40ff_0000u32),
            ([f13, f12, 0.0, 1.0], 0x4000_00ff),
            ([0.0, f12, -f13, 1.0], 0x40ff_ff00),
            ([-f13, f12, 0.0, 1.0], 0x40ff_00ff),
        ];
        for (p, colour) in points {
            self.ram.wv4(sp + 0x10, p);
            let c0 = self.ram.rv4(sp + 0x20);
            let c1 = self.ram.rv4(sp + 0x30);
            let c2 = self.ram.rv4(sp + 0x40);
            let v = self.ram.rv4(sp + 0x10);
            let mut o = [0.0f32; 4];
            for i in 0..4 {
                o[i] = c0[i] * v[0] + c1[i] * v[1] + c2[i] * v[2];
            }
            self.ram.wv4(sp + 0x10, o);
            let x = self.ram.rf32(sp + 0x10) + self.ram.rf32(sp + 0x50);
            self.ram.wf32(sp + 0x10, x);
            let z = self.ram.rf32(sp + 0x18) + self.ram.rf32(sp + 0x58);
            self.ram.wf32(sp + 0x18, z);
            if self.f_17ac78(sp, 0x001f_4590, sp + 0x10, 0, 0, 0, 0, 0.0, 0.0) == 0 {
                let sx = div16(self.ram.ri32(sp));
                let mut sy = div16(self.ram.ri32(sp + 4));
                if self.ram.ri8(0x001f_420f) == 0 {
                    let h = self.ram.ri16(0x001f_41b6) as i32;
                    sy = sy.wrapping_sub(h).wrapping_shl(1).wrapping_add(h);
                }
                let pos = ((sy.wrapping_sub(4) as u32 as u64) << 32) | sx.wrapping_add(2) as u32 as u64;
                self.f_114eb8(0x1_0000_0000, pos, 0x4_0000_0004, colour);
            }
        }
    }

    /// 0x17a508: a debug shadow / gauge drawn for a point (0x17ac78 projection of a sine-placed point, a1's record,
    /// default 0x1f6e30; a2 default 0x1f6e68): bars and rectangles by the record's flags (+0: 1 a marker
    /// 0x17a930, 2 / 4 / 8 / 0x10 the bars), clipped to the screen's lines.
    pub(crate) fn f_17a508(&mut self, a0: u32, a1: u32, a2: u32) {
        let sp = FRAME_17A508;
        let s7 = a0;
        let mut s0 = a1;
        let mut s4 = a2;
        let s6 = self.f_120c5c(self.ram.rf32(0x001f_4558), self.ram.rf32(0x001f_4578));
        let s5: u64 = 0x1_0000_0000;
        let s2 = (self.ram.ri16(0x001f_41b6) as i32).wrapping_sub(self.ram.ri16(0x001f_41ba) as i32).wrapping_shl(1);
        if s0 == 0 {
            s0 = 0x001f_6e30;
        }
        if s4 == 0 {
            s4 = 0x001f_6e68;
        }
        let v0 = s6.wrapping_add(2);
        let v1 = (v0 as i32) >> 2;
        let table = self.ram.r32(0x0020_c4d4);
        let x = self.ram.rf32((v0 & 0xfffc).wrapping_add(table)) * self.ram.rf32(s0 + 0x18);
        self.ram.wf32(sp + 0x10, x);
        self.ram.w32(sp + 0x14, self.ram.r32(s0 + 0x1c));
        let z = self.ram.rf32(((v1.wrapping_add(0x1000) as u32 & 0x3fff) << 2).wrapping_add(table)) * self.ram.rf32(s0 + 0x18);
        self.ram.wf32(sp + 0x18, z);
        self.ram.wf32(sp + 0x1c, 1.0);
        let hit = self.f_17ac78(sp, 0x001f_4590, sp + 0x10, 0, 0, 0, 0, 0.0, 0.0);
        let mut s1 = div16(self.ram.ri32(sp + 4));
        if self.ram.ri8(0x001f_420f) == 0 {
            let h = self.ram.ri16(0x001f_41b6) as i32;
            s1 = s1.wrapping_sub(h).wrapping_shl(1).wrapping_add(h);
        }
        let top = self.ram.ri16(0x001f_41ba) as i32;
        s1 = s1.wrapping_sub(top);
        let s3 = self.ram.r32(s0);
        let hi = |v: i32| (v as u32 as u64) << 32;
        let left = self.ram.ri16(0x001f_41b8) as i32 as u32 as u64;
        let width = self.ram.ri16(0x001f_41b0) as i32 as u32 as u64;
        if hit != 0 {
            if s3 & 2 != 0 {
                let colour = self.ram.r32(s0 + 4);
                self.f_114eb8(s5, hi(top) | left, hi(s2) | width, colour);
            }
            return;
        }
        let w = |m: &Machine, o: u32| m.ram.ri32(s0 + o);
        if s3 & 2 != 0 {
            let a3 = s1.wrapping_sub(w(self, 0x34)).wrapping_sub(w(self, 0x20));
            if a3 >= 0 {
                let t = self.ram.ri16(0x001f_41ba) as i32;
                let l = self.ram.ri16(0x001f_41b8) as i32 as u32 as u64;
                let wd = self.ram.ri16(0x001f_41b0) as i32 as u32 as u64;
                let colour = self.ram.r32(s0 + 4);
                self.f_114eb8(s5, hi(t) | l, hi(a3) | wd, colour);
                self.f_11c2d8();
            }
        }
        if s3 & 4 != 0 {
            let v1 = s1.wrapping_sub(w(self, 0x34));
            if v1 >= 0 && v1.wrapping_sub(w(self, 0x20)) < s2 {
                self.ram.w32(0x001f_4e20, 0x001f_4dd8);
                self.ram.w32(0x001f_4dd8, self.ram.r32(s0 + 4));
                self.ram.w32(0x001f_4ddc, self.ram.r32(s0 + 4));
                self.ram.w32(0x001f_4de0, self.ram.r32(s0 + 8));
                self.ram.w32(0x001f_4de4, self.ram.r32(s0 + 8));
                let a1v = (self.ram.ri16(0x001f_41ba) as i32).wrapping_add(s1).wrapping_sub(w(self, 0x34)).wrapping_sub(w(self, 0x20));
                let l = self.ram.ri16(0x001f_41b8) as i32 as u32 as u64;
                let wd = self.ram.ri16(0x001f_41b0) as i32 as u32 as u64;
                self.f_115280(s5, hi(a1v) | l, hi(w(self, 0x20)) | wd);
                self.f_11c2d8();
            }
        }
        if s3 & 1 != 0 && s1 >= 0 {
            let a1v = s1.wrapping_sub(w(self, 0x34));
            if a1v < s2 {
                self.f_17a930(s5, hi(a1v), s6, s7, s0, s4);
            }
        }
        if s3 & 0x10 != 0 {
            if s1.wrapping_add(w(self, 0x24)) >= 0 && s1 < s2 {
                self.ram.w32(0x001f_4e20, 0x001f_4dd8);
                self.ram.w32(0x001f_4dd8, self.ram.r32(s0 + 0xc));
                self.ram.w32(0x001f_4ddc, self.ram.r32(s0 + 0xc));
                self.ram.w32(0x001f_4de0, self.ram.r32(s0 + 0x10));
                self.ram.w32(0x001f_4de4, self.ram.r32(s0 + 0x10));
                let a1v = (self.ram.ri16(0x001f_41ba) as i32).wrapping_add(s1);
                let l = self.ram.ri16(0x001f_41b8) as i32 as u32 as u64;
                let wd = self.ram.ri16(0x001f_41b0) as i32 as u32 as u64;
                self.f_115280(s5, hi(a1v) | l, hi(w(self, 0x24)) | wd);
            }
        }
        if s3 & 8 != 0 {
            let a0v = w(self, 0x24);
            let a2v = s1.wrapping_add(a0v);
            if a2v < s2 {
                let a1v = (self.ram.ri16(0x001f_41ba) as i32).wrapping_add(s1).wrapping_add(a0v);
                let l = self.ram.ri16(0x001f_41b8) as i32 as u32 as u64;
                let wd = self.ram.ri16(0x001f_41b0) as i32 as u32 as u64;
                let colour = self.ram.r32(s0 + 0x10);
                self.f_114eb8(s5, hi(a1v) | l, hi(s2.wrapping_sub(a2v)) | wd, colour);
            }
        }
        self.f_11c2d8();
    }

    /// The effect record (0x70 bytes) of the model object `o`'s motion slot `slot`: (its part index, its address),
    /// None when the object has no effect records (+0x18).
    fn bsys_effect_of(&self, o: u32, slot: u32) -> Option<(i32, u32)> {
        let set = self.ram.r32(self.ram.r32(o + 0x10) + 0x1c);
        let ent = self.ram.r32(o + 0x18);
        if ent == 0 {
            return None;
        }
        let idx = self.ram.ri16((slot << 1).wrapping_add(self.ram.r32(set + 0x28))) as i32;
        Some((idx, (idx.wrapping_mul(0x70) as u32).wrapping_add(ent)))
    }

    /// 0x18a124: an effect record's vector set (op 1a): a2 0 the offset (+0x50) / 1 the direction (+0x40) from the
    /// vector a3, 2 / 3 the same from the angles a3 turned into a direction (0x121b64 into 0x1f4090).
    pub(crate) fn f_18a124(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let Some((_, s1)) = self.bsys_effect_of(a0, a1) else {
            return;
        };
        match a2 as i32 {
            1 => self.ram.copy(s1 + 0x40, a3, 16),
            0 => self.ram.copy(s1 + 0x50, a3, 16),
            2 => {
                self.f_121b64(0x001f_4090, 0x001f_4090);
                self.ram.copy(s1 + 0x50, 0x001f_4090, 16);
            }
            3 => {
                self.f_121b64(0x001f_4090, 0x001f_4090);
                self.ram.copy(s1 + 0x40, 0x001f_4090, 16);
            }
            _ => {}
        }
    }

    /// 0x18a214: an effect record's float a2 (0..6: +0x14..+0x2c) set to f12 (op 1a).
    pub(crate) fn f_18a214(&mut self, a0: u32, a1: u32, a2: u32, f12: f32) {
        let Some((_, e)) = self.bsys_effect_of(a0, a1) else {
            return;
        };
        if a2 < 7 {
            self.ram.wf32(e + 0x14 + 4 * a2, f12);
        }
    }

    /// 0x18a2a4: an effect record's halfword a2 (0..15) set to a3 (op 1a).
    pub(crate) fn f_18a2a4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        const OFFS: [u32; 16] = [8, 0xa, 0xc, 0xe, 0x10, 0x12, 0x30, 0x32, 0x34, 0x36, 0x64, 0x66, 0x68, 0x6a, 0x6c, 0x6e];
        let v = a3 as u16;
        let Some((_, e)) = self.bsys_effect_of(a0, a1) else {
            return;
        };
        if a2 < 0x10 {
            self.ram.w16(e + OFFS[a2 as usize], v);
        }
    }

    /// 0x18a420: an effect record switched on (+4 |= 9) with the word a2 at +0x3c; a3: 1 its part (0xb0 bytes at
    /// +0x14) flagged (0x18a5ac), 2 / 4 / 8 the record's flags 0x2000000 / 0x4000 / 0x8000.
    pub(crate) fn f_18a420(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let Some((idx, s0)) = self.bsys_effect_of(a0, a1) else {
            return;
        };
        self.ram.w32(s0 + 4, self.ram.r32(s0 + 4) | 9);
        self.ram.w32(s0 + 0x3c, a2);
        if a3 & 1 != 0 {
            let p = (idx.wrapping_mul(0xb0) as u32).wrapping_add(self.ram.r32(a0 + 0x14));
            self.f_18a5ac(p, 0, 0, 0.0, 0.0, 0.0);
        }
        if a3 & 2 != 0 {
            self.ram.w32(s0 + 4, self.ram.r32(s0 + 4) | 0x0200_0000);
        }
        if a3 & 4 != 0 {
            self.ram.w32(s0 + 4, self.ram.r32(s0 + 4) | 0x4000);
        }
        if a3 & 8 != 0 {
            self.ram.w32(s0 + 4, self.ram.r32(s0 + 4) | 0x8000);
        }
    }

    /// 0x18a5d0: the effects' global flags (the program's small data 0x20d5dc) set to a0.
    pub(crate) fn f_18a5d0(&mut self, a0: u32, a1: u32, a2: u32, f12: f32, f13: f32, f14: f32) {
        let _ = (a1, a2, f12, f13, f14);
        self.ram.w32(0x0020_d5dc, a0);
    }

    /// The effects' wind vector (0x1f6fa0) copied to the eight slots at 0x210540.
    fn bsys_wind_spread(&mut self) {
        for i in 0..8 {
            self.ram.copy(0x0021_0540 + 0x10 * i, 0x001f_6fa0, 16);
        }
    }

    /// 0x18a6e4: the effects' wind vector cleared (and its eight copies).
    pub(crate) fn f_18a6e4(&mut self, f12: f32, f13: f32, f14: f32) {
        let _ = (f12, f13, f14);
        self.ram.wv4(0x001f_6fa0, [0.0; 4]);
        self.bsys_wind_spread();
    }

    /// 0x18a784: the effects' wind vector set from the vector a0 (and its eight copies).
    pub(crate) fn f_18a784(&mut self, a0: u32) {
        self.ram.copy(0x001f_6fa0, a0, 16);
        self.bsys_wind_spread();
    }

    /// The distance from the origin to a part's position in x / y (the VU0's sqrt of x^2 + y^2 of 0 - the part's
    /// +0x50), the effect starts measured from (0x18a8d0 / 0x18aa58's end). The set's part records are 0x90 bytes.
    fn bsys_effect_reach(&mut self, o: u32, idx: i32) -> f32 {
        self.ram.wv4(0x001f_4070, [0.0; 4]);
        let set = self.ram.r32(self.ram.r32(o + 0x10) + 0x1c);
        let p = (idx.wrapping_mul(0x90) as u32).wrapping_add(self.ram.r32(set + 0x18)) + 0x50;
        let a = self.ram.rv4(0x001f_4070);
        let b = self.ram.rv4(p);
        let d = [a[0] - b[0], a[1] - b[1]];
        (d[0] * d[0] + d[1] * d[1]).sqrt()
    }

    /// The common setup of 0x18a8d0 / 0x18aa58 from the effect description a1: the words +4..+0x14 (the record's
    /// +0x14..+0x24; a zero +0x10 clears the record's flag 4).
    fn bsys_effect_floats(&mut self, e: u32, a1: u32) {
        self.ram.w32(e + 0x18, self.ram.r32(a1 + 8));
        self.ram.w32(e + 0x1c, self.ram.r32(a1 + 0xc));
        let f1 = self.ram.rf32(a1 + 0x10);
        self.ram.wf32(e + 0x20, f1);
        if f1 == 0.0 {
            self.ram.w32(e, self.ram.r32(e) & 0xffff_fffb);
        }
        self.ram.w32(e + 0x24, self.ram.r32(a1 + 0x14));
    }

    /// The common end of 0x18a8d0 / 0x18aa58: the reach, the counters, the part, the description's last halfwords.
    fn bsys_effect_finish(&mut self, o: u32, e: u32, idx: i32, a1: u32) {
        let reach = self.bsys_effect_reach(o, idx);
        self.ram.wf32(e + 0x28, reach);
        self.ram.w32(e + 0x2c, 0);
        self.ram.w16(e + 0x30, 0);
        self.ram.w16(e + 0x32, idx as u16);
        self.ram.w16(e + 0x34, self.ram.r16(a1 + 0x20));
        self.ram.w16(e + 0x36, self.ram.r16(a1 + 0x22));
    }

    /// 0x18a8d0: an effect started on the model object a0's slot a2 from the description a1 (op 1a): flags, the
    /// halfwords, the floats, its vectors cleared, its reach; a3: its part flagged (0x18a5ac).
    pub(crate) fn f_18a8d0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let Some((idx, t0)) = self.bsys_effect_of(a0, a2) else {
            return;
        };
        self.ram.w32(t0, self.ram.r32(t0) | self.ram.r32(a1));
        self.ram.w32(t0 + 4, self.ram.r32(t0 + 4) | 0x17);
        self.ram.w16(t0 + 0x10, 0);
        self.ram.w16(t0 + 8, self.ram.r16(a1 + 0x18));
        self.ram.w16(t0 + 0xa, self.ram.r16(a1 + 0x1a));
        self.ram.w16(t0 + 0xc, self.ram.r16(a1 + 0x1c));
        self.ram.w16(t0 + 0xe, self.ram.r16(a1 + 0x1e));
        self.ram.wv4(t0 + 0x40, [0.0; 4]);
        self.ram.wv4(t0 + 0x50, [0.0; 4]);
        self.ram.w32(t0 + 0x14, self.ram.r32(a1 + 4));
        self.bsys_effect_floats(t0, a1);
        self.bsys_effect_finish(a0, t0, idx, a1);
        if a3 != 0 {
            let p = (idx.wrapping_mul(0xb0) as u32).wrapping_add(self.ram.r32(a0 + 0x14));
            self.f_18a5ac(p, 0, 0, 0.0, 0.0, 0.0);
        }
    }

    /// 0x18aa58: an effect started on the model object a0's slot a2 from the description a1 with options a3 (op
    /// 1a): 0x10 its direction from the description's angles (+0x24, +0x28; the part's matrix turned by them,
    /// 0x16ea48 / 0x1d7370) else flag 0x4000 and the angles kept at +0x58; 1 its part flagged (0x18a5ac).
    pub(crate) fn f_18aa58(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let s5 = a0;
        let s3 = a1;
        let s6 = a3;
        let set = self.ram.r32(self.ram.r32(s5 + 0x10) + 0x1c);
        let s7 = self.ram.r32(set + 0x18);
        let Some((s4, s2)) = self.bsys_effect_of(s5, a2) else {
            return;
        };
        let mut v0 = self.ram.r32(s2);
        if s6 & 0x10 == 0 {
            v0 |= 0x4000;
        }
        self.ram.w32(s2, v0 | self.ram.r32(s3));
        self.ram.w32(s2 + 4, self.ram.r32(s2 + 4) | 0x17);
        self.ram.w16(s2 + 0x10, 0);
        self.ram.w16(s2 + 8, self.ram.r16(s3 + 0x18));
        self.ram.w16(s2 + 0xa, self.ram.r16(s3 + 0x1a));
        self.ram.w16(s2 + 0xc, self.ram.r16(s3 + 0x1c));
        self.ram.w16(s2 + 0xe, self.ram.r16(s3 + 0x1e));
        self.ram.wv4(s2 + 0x40, [0.0; 4]);
        if s6 & 0x10 != 0 {
            let a = 0x001f_40a0;
            let f1 = self.ram.rf32(s3 + 0x28);
            if f1 == 0.0 {
                let f0 = self.ram.rf32(s3 + 0x24);
                self.ram.wf32(a, f0);
                self.ram.w32(a + 4, 0);
                self.ram.w32(a + 8, 0);
                self.ram.w32(a + 0xc, 0);
                if 180.0 < f0 {
                    self.ram.wf32(a, 180.0 - (f0 - 180.0));
                    self.ram.wf32(a + 4, 180.0);
                } else {
                    let f1 = self.ram.rf32(a);
                    if f1 < 0.0 {
                        self.ram.wf32(a, -f1);
                        let y = self.ram.rf32(a + 4) + 180.0;
                        self.ram.wf32(a + 4, y);
                    }
                }
            } else if f1 < 0.0 {
                let f0 = f1 + 360.0;
                self.ram.w32(a, self.ram.r32(s3 + 0x24));
                self.ram.wf32(a + 4, f0);
                self.ram.w32(a + 8, 0);
                self.ram.w32(a + 0xc, 0);
            } else {
                self.ram.w32(a, self.ram.r32(s3 + 0x24));
                self.ram.w32(a + 4, self.ram.r32(s2 + 0x2c));
                self.ram.w32(a + 8, 0);
                self.ram.w32(a + 0xc, 0);
            }
            self.f_121b64(0x001f_40a0, 0x001f_40a0);
            self.f_16ea48(0x001f_4170, 0x001f_40a0);
            let p = (s4.wrapping_mul(0x90) as u32).wrapping_add(s7) + 0x10;
            self.f_1d7370(p, p, 0x001f_4170, 0.0);
            self.ram.wv4(s2 + 0x50, [0.0; 4]);
        } else {
            self.ram.w32(s2 + 0x50, 0);
            self.ram.w32(s2 + 0x54, 0);
            self.ram.w32(s2 + 0x58, self.ram.r32(s3 + 0x24));
            self.ram.w32(s2 + 0x5c, self.ram.r32(s3 + 0x28));
        }
        self.ram.w32(s2 + 0x14, self.ram.r32(s3 + 4));
        self.bsys_effect_floats(s2, s3);
        self.bsys_effect_finish(s5, s2, s4, s3);
        if s6 & 1 != 0 {
            let p = (s4.wrapping_mul(0xb0) as u32).wrapping_add(self.ram.r32(s5 + 0x14));
            self.f_18a5ac(p, 0, 0, 0.0, 0.0, 0.0);
        }
    }

    /// 0x18adac: the model object a0's effect chains checked (the set's part records +8: the next part): each chained
    /// record's depth counted (+0x30), each root's chain linked back (+0x60) and its last record marked (+0x30 |=
    /// 0x8000); then the object posed (0x16eb68) and its set's frame set (0x10cf30).
    pub(crate) fn f_18adac(&mut self, a0: u32) {
        let s6 = a0;
        let set = self.ram.r32(self.ram.r32(s6 + 0x10) + 0x1c);
        let s3 = self.ram.r32(set + 0x18);
        let s5 = self.ram.ri32(set + 0x1c);
        let s2 = self.ram.r32(s6 + 0x18);
        let s4 = self.ram.r32(s6 + 0x14);
        // s1: the previous record of a walk; the program keeps it across the walks (its first use in the second
        // loop can read the one left over, the caller's s1 when none was set: 0 here)
        let mut s1: u32 = 0;
        let rec = |i: i32| (i.wrapping_mul(0x70) as u32).wrapping_add(s2);
        let next = |m: &Machine, i: i32| m.ram.ri32((i.wrapping_mul(0x90) as u32).wrapping_add(s3) + 8);
        let part = |m: &Machine, i: i32| m.ram.r32((i.wrapping_mul(0xb0) as u32).wrapping_add(s4));
        if s2 != 0 {
            for s0 in 0..s5.max(0) {
                let mut v1 = rec(s0);
                if self.ram.r32(v1 + 4) & 1 == 0 {
                    continue;
                }
                let mut a2: i32 = 0;
                let mut a1 = next(self, s0);
                loop {
                    if a1 < 0 {
                        break;
                    }
                    s1 = v1;
                    v1 = rec(a1);
                    if s1 == v1 {
                        self.f_1ebbd8(0x0020_5338);
                        break;
                    }
                    if self.ram.r32(v1 + 4) & 4 == 0 {
                        break;
                    }
                    if part(self, a1) & 8 == 0 {
                        break;
                    }
                    self.ram.w16(v1 + 0x30, self.ram.r16(v1 + 0x30).wrapping_add(1));
                    a1 = next(self, a1);
                    let old = a2;
                    a2 += 1;
                    if 0x1000_0000 < old {
                        self.f_1ebbd8(0x0020_5350);
                        break;
                    }
                }
            }
            for s0 in 0..s5.max(0) {
                let mut v1 = rec(s0);
                if self.ram.r32(v1 + 4) & 1 == 0 {
                    continue;
                }
                if self.ram.r16(v1 + 0x30) != 0 {
                    continue;
                }
                let mut a1 = next(self, s0);
                let mut a2: i32 = 0;
                loop {
                    if a1 < 0 {
                        break;
                    }
                    s1 = v1;
                    v1 = rec(a1);
                    if s1 == v1 {
                        self.f_1ebbd8(0x0020_5370);
                        break;
                    }
                    if self.ram.r32(v1 + 4) & 4 == 0 {
                        break;
                    }
                    if part(self, a1) & 8 == 0 {
                        break;
                    }
                    if self.ram.r32(v1 + 0x60) == 0 {
                        self.ram.w32(v1 + 0x60, s1);
                    }
                    a1 = next(self, a1);
                    let old = a2;
                    a2 += 1;
                    if 0x1000_0000 < old {
                        self.f_1ebbd8(0x0020_5388);
                        break;
                    }
                }
                self.ram.w16(s1 + 0x30, self.ram.r16(s1 + 0x30) | 0x8000);
            }
        }
        self.f_16eb68(s6);
        let (set, frame) = (self.ram.r32(s6 + 0x10), self.ram.r32(s6 + 0x1c));
        self.f_10cf30(set, frame);
    }

    /// 0x18d9d4: the model object a0's particle list built (op 1a) from the item list a2 (16 bytes per item, ended by
    /// a negative slot; kinds 0x12 / 0x22 take one / two more items) into a new block (0x125ba8, pool 0x1f5138)
    /// stored at *a1 (nothing when *a1 is set already); a3 its options (0xffff flags, 0x10000 / 0x20000 / 0x40000 /
    /// 0x80000 switches). Each item: the slot's effect record linked (+0x66.., the item's number), a 0x40 byte entry
    /// (kind 8 a spring to a part, 4 a fixed point, 0x3f0010 a plane / box) filled from the part records. The program
    /// returns the items' count (the signature has no result).
    pub(crate) fn f_18d9d4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let s0 = a1;
        let mut s2 = a2;
        let fp = a3;
        let s6 = self.ram.r32(a0 + 0x1c);
        let set = self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c);
        let s5 = self.ram.r32(set + 0x18);
        let s7 = self.ram.r32(set + 0x28);
        let ent = self.ram.r32(a0 + 0x18);
        if ent == 0 {
            return;
        }
        if self.ram.r32(s0) != 0 {
            return;
        }
        let mut count: i32 = 0;
        let mut s3: u32 = 0;
        if self.ram.ri32(s2) >= 0 {
            loop {
                let v = self.ram.r8(s2 + (s3 << 4) + 4);
                if v == 0x12 {
                    s3 += 1;
                } else if v == 0x22 {
                    s3 += 2;
                }
                s3 += 1;
                count += 1;
                if self.ram.ri32(s2 + (s3 << 4)) < 0 {
                    break;
                }
            }
        }
        if count == 0 {
            return;
        }
        let blk = self.f_125ba8(count as u32, 0x001f_5138);
        if fp & 0x1_0000 != 0 {
            self.ram.w32(blk + 0x2c, self.ram.r32(blk + 0x2c) | 0x4000_0000);
        }
        self.ram.w32(blk + 0x30, (fp & 0xffff) | self.ram.r32(blk + 0x30));
        self.ram.w32(s0, blk);
        let s4 = self.ram.r32(blk + 0x3c);
        if count <= 0 {
            return;
        }
        let tenth = |m: &mut Machine, src: u32, c: u32| -> f32 {
            let x = m.ram.rf32(src) as f64;
            (x * f64::from_bits(m.ram.r64(c))) as f32
        };
        let neg_tenth = |m: &mut Machine, src: u32, c: u32| -> f32 {
            let x = m.ram.rf32(src) as f64;
            (0.0 - x * f64::from_bits(m.ram.r64(c))) as f32
        };
        let part_rec = |i: i32| (i.wrapping_mul(0x90) as u32).wrapping_add(s5);
        let mut s3: i32 = 0;
        loop {
            let slot = self.ram.r32(s2);
            let s1 = self.ram.ri16((slot << 1).wrapping_add(s7)) as i32;
            let e = (s1.wrapping_mul(0x70) as u32).wrapping_add(ent);
            if fp & 0x2_0000 != 0 {
                self.ram.w32(e + 4, self.ram.r32(e + 4) | 0x4000_0000);
            }
            if fp & 0x4_0000 != 0 {
                self.ram.w32(e + 4, self.ram.r32(e + 4) | 0x2000_0000);
            }
            if fp & 0x8_0000 == 0 {
                self.ram.w32(e + 4, self.ram.r32(e + 4) | 0x8000_0000);
            }
            if self.ram.ri16(e + 0x66) == -1 {
                self.ram.w16(e + 0x66, s3 as u16);
            } else {
                for k in 1..5 {
                    let a = e + 0x66 + 2 * k;
                    if self.ram.ri16(a) == -1 {
                        self.ram.w16(a, s3 as u16);
                        break;
                    }
                }
            }
            let q = ((s3 as u32) << 6).wrapping_add(s4);
            self.ram.w32(q + 8, self.ram.r32(s2));
            self.ram.w32(q + 4, s6.wrapping_add((s1 as u32) << 6));
            let kind = self.ram.r8(s2 + 4);
            // the spring's tail (0x18dd40): flagged, the target part's matrix row 3
            let spring_tail = |m: &mut Machine| {
                m.ram.w32(q, m.ram.r32(q) | 0x1000_0000);
                m.ram.copy(q + 0x30, s6.wrapping_add((s1 as u32) << 6) + 0x30, 16);
            };
            let other = |m: &Machine| m.ram.ri16((m.ram.r32(s2 + 8) << 1).wrapping_add(s7)) as i32;
            match kind {
                1 => {
                    self.ram.w32(q, 8);
                    self.ram.copy(q + 0x20, part_rec(s1) + 0x50, 16);
                    let f = tenth(self, s2 + 0xc, 0x0020_5900);
                    self.ram.wf32(q + 0x2c, f);
                    if self.ram.r32(s2 + 4) & 0x200 != 0 {
                        spring_tail(self);
                        s2 += 0x10;
                    } else if self.ram.r32(s2 + 4) & 0x100 != 0 {
                        let o = other(self);
                        self.ram.w32(q + 0xc, s6.wrapping_add((o as u32) << 6));
                        let o = other(self);
                        self.ram.copy(q + 0x30, part_rec(o) + 0x50, 16);
                        self.ram.wf32(q + 0x3c, 1.0);
                        s2 += 0x10;
                    } else {
                        self.ram.w32(q + 0xc, self.ram.r32(q + 4));
                        self.ram.w32(q + 0x30, 0);
                        self.ram.w32(q + 0x34, 0);
                        self.ram.w32(q + 0x38, 0);
                        self.ram.wf32(q + 0x3c, 1.0);
                        s2 += 0x10;
                    }
                }
                0x10 | 0x11 => {
                    self.ram.w32(q, 4);
                    if kind == 0x10 {
                        self.ram.w32(q + 0x20, 0);
                        self.ram.w32(q + 0x24, 0);
                        self.ram.w32(q + 0x28, 0);
                    } else {
                        self.ram.copy(q + 0x20, part_rec(s1) + 0x50, 16);
                    }
                    let f = tenth(self, s2 + 0xc, 0x0020_5908);
                    s2 += 0x10;
                    self.ram.wf32(q + 0x2c, f);
                }
                0x12 => {
                    let n1 = s2 + 0x10;
                    self.ram.w32(q, 4);
                    self.ram.w32(q + 0x20, self.ram.r32(s2 + 0x10));
                    self.ram.w32(q + 0x24, self.ram.r32(n1 + 4));
                    self.ram.w32(q + 0x28, self.ram.r32(n1 + 8));
                    self.ram.w32(q + 0x2c, self.ram.r32(n1 + 0xc));
                    let f = tenth(self, s2 + 0xc, 0x0020_5910);
                    s2 = n1 + 0x10;
                    self.ram.wf32(q + 0x2c, f);
                }
                0x20 => {
                    self.ram.w32(q, 0x003f_0010);
                    self.ram.copy(q + 0x20, part_rec(s1) + 0x60, 16);
                    self.ram.w32(q + 0x2c, 0);
                    self.ram.copy(q + 0x30, part_rec(s1) + 0x70, 16);
                    self.ram.w32(q + 0x3c, 0);
                    s2 += 0x10;
                }
                0x21 => {
                    self.ram.w32(q, 0x003f_0010);
                    let f = neg_tenth(self, s2 + 0xc, 0x0020_5918);
                    self.ram.wf32(q + 0x20, f);
                    let f = neg_tenth(self, s2 + 0xc, 0x0020_5920);
                    self.ram.wf32(q + 0x24, f);
                    let f = neg_tenth(self, s2 + 0xc, 0x0020_5928);
                    self.ram.wf32(q + 0x28, f);
                    self.ram.w32(q + 0x2c, 0);
                    let f = tenth(self, s2 + 0xc, 0x0020_5930);
                    self.ram.wf32(q + 0x30, f);
                    let f = tenth(self, s2 + 0xc, 0x0020_5938);
                    self.ram.wf32(q + 0x34, f);
                    let f = tenth(self, s2 + 0xc, 0x0020_5940);
                    s2 += 0x10;
                    self.ram.wf32(q + 0x38, f);
                    self.ram.w32(q + 0x3c, 0);
                }
                0x22 => {
                    let n1 = s2 + 0x10;
                    self.ram.w32(q, 0x003f_0010);
                    self.ram.w32(q + 0x20, self.ram.r32(s2 + 0x10));
                    for k in 1..8 {
                        self.ram.w32(q + 0x20 + 4 * k, self.ram.r32(n1 + 4 * k));
                    }
                    s2 += 0x30;
                }
                _ => {
                    // every other kind (0x18dc04): a spring to the origin
                    self.ram.w32(q, 8);
                    self.ram.w32(q + 0x20, 0);
                    self.ram.w32(q + 0x24, 0);
                    self.ram.w32(q + 0x28, 0);
                    let f = tenth(self, s2 + 0xc, 0x0020_58f8);
                    self.ram.wf32(q + 0x2c, f);
                    if self.ram.r32(s2 + 4) & 0x200 != 0 {
                        spring_tail(self);
                        s2 += 0x10;
                    } else if self.ram.r32(s2 + 4) & 0x100 != 0 {
                        let o = other(self);
                        self.ram.w32(q + 0xc, s6.wrapping_add((o as u32) << 6));
                        self.ram.w32(q + 0x30, 0);
                        self.ram.w32(q + 0x34, 0);
                        self.ram.w32(q + 0x38, 0);
                        self.ram.wf32(q + 0x3c, 1.0);
                        s2 += 0x10;
                    } else {
                        self.ram.w32(q + 0xc, self.ram.r32(q + 4));
                        self.ram.copy(q + 0x30, part_rec(s1) + 0x50, 16);
                        self.ram.wf32(q + 0x3c, 1.0);
                        s2 += 0x10;
                    }
                }
            }
            s3 += 1;
            if s3 >= count {
                return;
            }
        }
    }

    /// 0x18e13c: the model object a0's effects run for the fighter a1 (op 1a): the fighter kept (0x20d5d4, its
    /// +0x15c at 0x20d5d8), one time in two (a random 0..15 < 8) the fighter's four wind slots (0x210540, by its
    /// +4) given a random part of the wind vector (0x1f6fa0) and each switched-on record with flag 4 a random one of
    /// them (+0x64); then every switched-on record stepped (0x18d59c).
    pub(crate) fn f_18e13c(&mut self, a0: u32, a1: u32) {
        let s6 = a0;
        let s4 = a1;
        let ent = self.ram.r32(s6 + 0x18);
        let frame = self.ram.r32(s6 + 0x1c);
        let set = self.ram.r32(self.ram.r32(s6 + 0x10) + 0x1c);
        let parts = self.ram.r32(set + 0x18);
        let fp = self.ram.ri32(set + 0x1c);
        if s4 == 0 || ent == 0 {
            return;
        }
        self.ram.w32(0x0020_d5d4, s4);
        self.ram.w32(0x0020_d5d8, self.ram.r32(s4 + 0x15c));
        let s5 = ((self.f_1ebc38() & 0x7fff) as i32) >> 11;
        let wind = 0x001f_6fa0;
        let slots = 0x0021_0540;
        let f21 = f32::from_bits(0x3000_0000);
        let zero = 0.0f32;
        if s5 < 8 {
            let mut s0 = (self.ram.ri16(s4 + 4) as i32).wrapping_shl(2);
            while s0 < (self.ram.ri16(s4 + 4) as i32 + 1).wrapping_shl(2) {
                let dst = ((s0 as u32) << 4).wrapping_add(slots);
                for k in 0..3u32 {
                    let w = self.ram.rf32(wind + 4 * k);
                    if zero < w {
                        let r = self.f_1ebc38() as i32 as f32;
                        let w = self.ram.rf32(wind + 4 * k);
                        self.ram.wf32(dst + 4 * k, (w - zero) * r * f21 + zero);
                    } else if w < zero {
                        let r = self.f_1ebc38() as i32 as f32;
                        let w = self.ram.rf32(wind + 4 * k);
                        self.ram.wf32(dst + 4 * k, (zero - w) * r * f21 + w);
                    } else {
                        self.ram.w32(dst + 4 * k, 0);
                    }
                }
                s0 += 1;
            }
        }
        for s1 in 0..fp.max(0) {
            let s0 = (s1.wrapping_mul(0x70) as u32).wrapping_add(ent);
            if self.ram.r32(s0 + 4) & 1 == 0 {
                continue;
            }
            if s5 < 8 && self.ram.r32(s0) & 4 != 0 {
                let r = ((self.f_1ebc38() & 0x7fff) as i32) >> 13;
                let v = (self.ram.ri16(s4 + 4) as i32).wrapping_shl(2).wrapping_add(r);
                self.ram.w16(s0 + 0x64, v as u16);
            }
            self.f_18d59c(s6, frame, parts, s1 as u32);
        }
    }

    /// 0x18e504: the model object a0's particle lists (+0xb0, +0xb4) given back to their pool (0x125e14, 0x1f5138).
    pub(crate) fn f_18e504(&mut self, a0: u32) {
        if self.ram.r32(a0 + 0x18) == 0 {
            return;
        }
        let p = self.ram.r32(a0 + 0xb0);
        if p != 0 {
            self.f_125e14(p, 0x001f_5138);
            self.ram.w32(a0 + 0xb0, 0);
        }
        let p = self.ram.r32(a0 + 0xb4);
        if p != 0 {
            self.f_125e14(p, 0x001f_5138);
            self.ram.w32(a0 + 0xb4, 0);
        }
    }

    /// 0x18e568: the model object a0's switched-on effect records with flag 4 (+4: 1 and 4) given flag 2.
    pub(crate) fn f_18e568(&mut self, a0: u32) {
        let t0 = self.ram.r32(a0 + 0x18);
        let set = self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c);
        let n = self.ram.ri32(set + 0x1c);
        if t0 == 0 {
            return;
        }
        for i in 0..n.max(0) {
            let v1 = (i.wrapping_mul(0x70) as u32).wrapping_add(t0);
            if self.ram.r64(v1) & 0x5_0000_0000 == 0x5_0000_0000 {
                self.ram.w32(v1 + 4, self.ram.r32(v1 + 4) | 2);
            }
        }
    }

    /// 0x1c467c: the sound bank a1 loaded for the sound set a0 (0x1c4078 its name): `SE\<name>.CFG` / `.WFP` read
    /// into the sound driver (0x1c8938 the first set up when a1 is 0, else 0x1c8b8c); errors printed. The program
    /// returns a1, 0 or -1 (the signature has no result).
    pub(crate) fn f_1c467c(&mut self, a0: u32, a1: u32) {
        let sp = FRAME_1C467C;
        let s1 = a1;
        let s0 = self.f_1c4078(a0, a1, 0, 0);
        if s0 == 1 || s0 == 0 {
            return;
        }
        self.f_1ebd30(sp, 0x0020_89d0, [s0, 0, 0, 0, 0, 0]);
        let s2 = sp + 0x100;
        self.f_1ebd30(s2, 0x0020_89e0, [s0, 0, 0, 0, 0, 0]);
        self.ram.w32(0x0020_dccc, 0xffff_ffff);
        if s1 == 0 {
            let v = self.ram.r32(0x0020_dcd0);
            if self.f_1c8938(sp, s2, v) != 0 {
                self.f_1ebbd8(0x0020_89f0);
            }
        } else if self.f_1c8b8c(s1, sp, s2) != 0 {
            self.f_1ebbd8(0x0020_8a18);
        }
    }

    /// 0x1c4830: the sound driver's command 0x10b (through 0x1c484c).
    pub(crate) fn f_1c4830(&mut self) {
        self.f_1c484c();
    }

    /// 0x1c484c: the sound driver's command 0x10b with the arguments 3, 2 (0x1c9040).
    pub(crate) fn f_1c484c(&mut self) {
        self.f_1c9040(0, 0, 0x10b, 3, 2, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// 0x1c4878: the sound driver's command 0x104 with the four bytes (a1, a0 when 0..9, a2, a3): its result.
    pub(crate) fn f_1c4878(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        let sp = FRAME_1C4878;
        // a0 >= 10 leaves the caller's t0 there (unknown): 0
        let t0 = if a0 < 10 { a0 } else { 0 };
        self.ram.w8(sp, a1 as u8);
        self.ram.w8(sp + 1, t0 as u8);
        self.ram.w8(sp + 2, a2 as u8);
        self.ram.w8(sp + 3, a3 as u8);
        self.f_1c9040(0, 0, 0x104, 3, sp as u64, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    }

    /// 0x1c4924: the sound a0 (1..9) started: the sound commands 0x103 then 0x100 with it (0x1c5128).
    pub(crate) fn f_1c4924(&mut self, a0: u32) {
        // a0 outside 1..9 leaves the caller's s0 there (unknown): 0
        let s0 = if a0.wrapping_sub(1) < 9 { a0 } else { 0 };
        self.f_1c5128(0x103, s0);
        self.f_1c5128(0x100, s0);
    }

    /// 0x1c4e64: the sound driver restarted: a delay (100000 turns), 0x1c8ed4, then 0x1c49d4(3).
    pub(crate) fn f_1c4e64(&mut self) {
        self.f_1c8ed4();
        self.f_1c49d4(3, 0);
    }

    /// 0x1c4edc: the sound driver's 0x1c8f00.
    pub(crate) fn f_1c4edc(&mut self) {
        self.f_1c8f00();
    }

    /// 0x1c4ef8: the sound driver's 0x1c8f30.
    pub(crate) fn f_1c4ef8(&mut self) {
        self.f_1c8f30();
    }

    /// 0x1c4f14: the sound driver's 0x1c8f60(0x10).
    pub(crate) fn f_1c4f14(&mut self) {
        self.f_1c8f60(0x10);
    }

    /// 0x1d55c0: the file system's open: the name a0 (at most 0x3ff characters) and the flags a1, the mode a2 sent to
    /// the IOP's file server (0x1d4c50, the request at 0x214c40); the file's handle (its slot's index from 0x215950)
    /// or a negative error.
    pub(crate) fn f_1d55c0(&mut self, a0: u32, a1: u32, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) -> u32 {
        let _ = (a3, a4, a5, a6, a7);
        let s0 = a0;
        let s3 = a1;
        let s2 = 0x0021_4c40;
        if self.ram.r32(0x001f_9314) == 0 {
            self.f_1d53d8();
        }
        if self.f_1d5520() != 0 {
            return 0xfffe_fffc;
        }
        if self.f_1d53c0() != 0 {
            return (-0x10i32) as u32;
        }
        let s1 = self.f_1d5318();
        if s1 == 0 {
            self.f_1d53c8();
            return (-0x13i32) as u32;
        }
        let mut t0: u32 = 0;
        let v1 = self.ram.r8(s0);
        self.ram.w8(s2 + 8, v1);
        if v1 != 0 {
            loop {
                t0 += 1;
                if t0 >= 0x400 {
                    break;
                }
                let c = self.ram.r8(s0 + t0);
                self.ram.w8(s2 + 8 + t0, c);
                if c == 0 {
                    break;
                }
            }
        }
        if t0 == 0x400 {
            self.ram.w8(s2 + 0x407, 0);
            t0 = 0x3ff;
        }
        self.ram.w32(s2 + 4, a2 as u32);
        self.ram.w32(s2, s3 & 0x0fff_ffff);
        let t1 = 0x0021_5880;
        if (self.f_1d4c50(0x0021_5a50, 0, 0, s2, t0 + 9, t1, 4, 0) as i32) < 0 {
            self.f_1d53c8();
            return (-1i32) as u32;
        }
        let r = self.ram.ri32(t1 | 0x2000_0000);
        self.f_1d53c8();
        if r >= 0 {
            let v1 = self.ram.r32(s1 + 4);
            self.ram.w32(s1, r as u32);
            self.ram.w32(s1 + 4, v1 | s3);
            ((s1.wrapping_sub(0x0021_5950) as i32) >> 4) as u32
        } else {
            self.ram.w32(s1 + 4, 0);
            r as u32
        }
    }

    /// 0x1d7a20: the matrix a0's rows from the vectors a1, a2, a3 (each through 0x1d75a0 with -1, stored by
    /// 0x1d7400), row 3 (0, 0, 0, 1), then the matrix through 0x1d7438.
    pub(crate) fn f_1d7a20(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let sp = FRAME_1D7A20;
        let f20 = -1.0f32;
        self.f_1d75a0(sp, a1, a2, f20);
        self.f_1d7400(a0, sp, a2, f20);
        self.f_1d75a0(sp, a2, a2, f20);
        self.f_1d7400(a0 + 0x10, sp, a2, f20);
        self.f_1d75a0(sp, a3, a2, f20);
        self.f_1d7400(a0 + 0x20, sp, a2, f20);
        self.ram.wf32(a0 + 0x30, 0.0);
        self.ram.wf32(a0 + 0x3c, 1.0);
        self.ram.wf32(a0 + 0x38, 0.0);
        self.ram.wf32(a0 + 0x34, 0.0);
        self.f_1d7438(a0, a0, a2, f20);
    }

    /// 0x1d7ae0: the matrix a0's four rows set from the vectors a1, a2, a3, a4 (0x1d75e8 each).
    pub(crate) fn f_1d7ae0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        self.f_1d75e8(a0, a1, 0.0);
        self.f_1d75e8(a0 + 0x10, a2, 0.0);
        self.f_1d75e8(a0 + 0x20, a3, 0.0);
        self.f_1d75e8(a0 + 0x30, a4, 0.0);
    }

    /// 0x1d7c50: the matrix a0 for the plane / point (f12, f13, f14) and the direction a1: a2 non-zero a planar
    /// shadow's matrix (row and column 3 from them), else a projection through the point.
    pub(crate) fn f_1d7c50(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, f12: f32, f13: f32, f14: f32) {
        let _ = (a3, a4);
        let (f16, f15) = (f12, f13);
        let w = |m: &mut Machine, k: u32, v: f32| m.ram.wf32(a0 + 4 * k, v);
        if a2 != 0 {
            let f1 = self.ram.rf32(a1);
            let f2 = self.ram.rf32(a1 + 4);
            let f3 = self.ram.rf32(a1 + 8);
            let f9 = f16 * f1;
            let f10 = f15 * f2;
            let f5 = 1.0f32;
            let f6 = f14 * f3;
            w(self, 3, f16);
            w(self, 7, f15);
            w(self, 11, f14);
            w(self, 12, -f1);
            let f0 = f9 + f10;
            w(self, 13, -f2);
            let f0 = f0 + f6;
            w(self, 14, -f3);
            let f0 = f5 - f0;
            w(self, 4, f15 * f1);
            w(self, 1, f16 * f2);
            w(self, 8, f14 * f1);
            w(self, 9, f14 * f2);
            w(self, 15, f0 - f5);
            w(self, 0, f9 + f0);
            w(self, 5, f10 + f0);
            w(self, 10, f6 + f0);
            w(self, 2, f16 * f3);
            w(self, 6, f15 * f3);
        } else {
            let f2 = self.ram.rf32(a1);
            let f4 = self.ram.rf32(a1 + 4);
            let f7 = self.ram.rf32(a1 + 8);
            let f5 = f16 * f2;
            let f6 = f15 * f4;
            let f8 = f14 * f7;
            self.ram.w32(a0 + 0xc, 0);
            self.ram.w32(a0 + 0x1c, 0);
            self.ram.w32(a0 + 0x2c, 0);
            let f9 = -f2;
            let f0 = f5 + f6;
            let f10 = f14 * f4;
            let f11 = -f4;
            let f0 = f0 + f8;
            let f3 = f15 * f2;
            let f12b = f16 * f7;
            let f1 = -1.0f32 / f0;
            let f5 = f5 - f0;
            let f6 = f6 - f0;
            let f8 = f8 - f0;
            let f13b = f15 * f7;
            let f0 = -f0;
            let f2 = f14 * f2;
            let f4 = f16 * f4;
            let f7 = -f7;
            w(self, 15, f1 * f0);
            w(self, 0, f1 * f5);
            w(self, 4, f1 * f3);
            w(self, 8, f1 * f2);
            w(self, 12, f1 * f9);
            w(self, 1, f1 * f4);
            w(self, 5, f1 * f6);
            w(self, 9, f1 * f10);
            w(self, 13, f1 * f11);
            w(self, 2, f1 * f12b);
            w(self, 6, f1 * f13b);
            w(self, 10, f1 * f8);
            w(self, 14, f1 * f7);
        }
    }

    /// 0x1ebfc4: the C library's strcat: the string a1 copied (0x1ec3c4) to the end of the string a0. The program
    /// returns a0 (the signature has no result).
    pub(crate) fn f_1ebfc4(&mut self, a0: u32, a1: u32) {
        let mut p = a0;
        while self.ram.r8(p) != 0 {
            p += 1;
        }
        self.f_1ec3c4(p, a1);
    }
}
