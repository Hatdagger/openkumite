//! The PS2 game's code at 0x135000..0x138000, ported (engine addition): see `prog` for the conventions. The
//! fighter's per-frame pipeline: the next move's decision from the pad (0x1364fc and its per-state helpers), the
//! frame's stages (begin 0x136c78, input 0x136e58, logic 0x136ee8, motion 0x136f74, pose 0x136fe0, contact 0x137020,
//! the character's own step 0x1370fc), the fighter's measures against the opponent (0x1376f8, 0x13794c, 0x137b7c),
//! its push forces (0x137df4) and the fighter table at 0x1f54f8.
//!
//! The decision helpers share words of the program's small data (gp relative): 0x20df50 the chosen move (-1 none),
//! 0x20df54 the alternative (a cancel's or a chain's, -1 none), 0x20df58 the held directions (0x36e & 0xf000),
//! 0x20df60 the pressed buttons (0x374), 0x20df64 the pressed directions (0x376 & 0xf000), 0x20df68 the held buttons
//! (0x370). A helper's result -2 means "no decision, go on".
//!
//! State: none (the game's memory)

// unit_arg: the V0 shim on callees whose signature lacks the result; neg_cmp: the FPU compares kept NaN-exact.
#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return, clippy::unit_arg, clippy::neg_cmp_op_on_partial_ord)]

use super::super::Machine;

/// The chosen move (gp - 0x5fa0).
const MOVE: u32 = 0x0020_df50;
/// The alternative move (gp - 0x5f9c).
const ALT: u32 = 0x0020_df54;
/// The held directions (gp - 0x5f98).
const HELD_DIR: u32 = 0x0020_df58;
/// The pressed buttons (gp - 0x5f90).
const PRESSED: u32 = 0x0020_df60;
/// The pressed directions (gp - 0x5f8c).
const PRESSED_DIR: u32 = 0x0020_df64;
/// The held buttons (gp - 0x5f88).
const HELD: u32 = 0x0020_df68;
/// The fight's phase word (gp - 0x6900).
const PHASE: u32 = 0x0020_d5f0;
/// The four fighters' records (pointers, 0 none).
const FIGHTERS: u32 = 0x001f_54f8;
/// "No decision": the helpers' -2.
const NONE: u32 = 0xffff_fffe;
/// 10.0 as a double's bits.
const TEN: u64 = 0x4024_0000_0000_0000;
/// 40.0 as a double's bits.
const FORTY: u64 = 0x4044_0000_0000_0000;

/// Locals the program keeps on its stack and passes by address: places in the EE thread's stack region (the top
/// 1 MiB of RAM, which the ported code never uses otherwise), one per function so they never overlap.
const LOCAL_1376B4: u32 = 0x01f3_76b0;
const LOCAL_1376F8: u32 = 0x01f3_7700;
const LOCAL_13794C: u32 = 0x01f3_7950;

/// A callee's v0 whichever way its generated signature reads: some signatures (0x1349c4, 0x134da0, 0x139964) missed
/// the result the program uses; while they give none, `dflt` stands in.
trait V0 {
    fn v0(self, dflt: u32) -> u32;
}
impl V0 for u32 {
    fn v0(self, _: u32) -> u32 {
        self
    }
}
impl V0 for () {
    fn v0(self, dflt: u32) -> u32 {
        dflt
    }
}

#[inline]
fn sub4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

/// VU0's length of xyz: (x*x + y*y) + z*z, then its square root (VSQRT takes the magnitude).
#[inline]
fn len3(d: [f32; 4]) -> f32 {
    let x = d[0] * d[0] + d[1] * d[1];
    (x + d[2] * d[2]).abs().sqrt()
}

/// VU0's halfway point: a * 0.5 + b * 0.5 on all four lanes.
#[inline]
fn mid4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] * 0.5 + b[0] * 0.5, a[1] * 0.5 + b[1] * 0.5, a[2] * 0.5 + b[2] * 0.5, a[3] * 0.5 + b[3] * 0.5]
}

/// The integer division by 256 the program writes as (x < 0 ? x + 255 : x) >> 8.
#[inline]
fn div256(x: i32) -> i32 {
    (if x < 0 { x.wrapping_add(0xff) } else { x }) >> 8
}

impl Machine {
    /// The height (+0x34, the translation's y) of the fighter's model matrix for part `part` (the model's matrices at
    /// model + 0x1c, 0x40 bytes each): the matrix index looked up, then the model and its table re-read.
    fn b135_bone_y(&mut self, fighter: u32, part: u32) -> f32 {
        let idx = self.f_16e40c(self.ram.r32(fighter + 0x110), part);
        let tbl = self.ram.r32(self.ram.r32(fighter + 0x110) + 0x1c);
        self.ram.rf32((idx << 6).wrapping_add(tbl).wrapping_add(0x34))
    }

    /// The pressed-button choice the decision helpers repeat: punch (0x80), kick (0x40), beast (0x20) giving the
    /// alternative move `codes[0]`, `[1]` or `[2]` (nothing when none is pressed).
    fn b135_alt_by_button(&mut self, codes: [u32; 3]) {
        if self.ram.r32(PRESSED) & 0x80 != 0 {
            self.ram.w32(ALT, codes[0]);
        } else if self.ram.r32(PRESSED) & 0x40 != 0 {
            self.ram.w32(ALT, codes[1]);
        } else if self.ram.r32(PRESSED) & 0x20 != 0 {
            self.ram.w32(ALT, codes[2]);
        }
    }

    /// The beast change's start (0x13648c in 0x135b38): the cancel state and the queue reset, the change asked for
    /// (0xbd when refused); the change's effect (0x11f58c) for a fighter with 0xa == 0, the change motion: 0xbe.
    fn b135_beast_change(&mut self, s0: u32) -> u32 {
        self.f_13ea54(s0);
        self.f_138960(s0);
        if self.f_13d6a0(s0) == 0 {
            return 0xbd;
        }
        if self.ram.ri16(s0 + 0xa) == 0 {
            self.f_11f58c(self.ram.ri16(s0 + 4) as i32 as u32, 0x3c, 1, 0x3c, 0xff);
        }
        self.f_1337f0(s0, 4);
        0xbe
    }

    /// 0x135290: the decision while guarding or crouch-guarding (0x128 & 0x30000): the guard timer (0x298) run down,
    /// a guard break flagged; at 0 the guard's move by the held direction (0x71.. standing, 0x77.. crouching; a held
    /// guard-break flag gives the alternative 0x1e / 0x1f). The result: -2 (or the chosen move when 0x128 & 0x8000000).
    pub(crate) fn f_135290(&mut self, a0: u32) -> u32 {
        let s = a0;
        if self.ram.r32(s + 0x128) & 0x0800_0000 != 0 {
            return self.ram.r32(MOVE);
        }
        self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x8000);
        let v1 = self.ram.ri32(s + 0x298);
        if v1 > 0 {
            let n = v1.wrapping_sub(self.ram.ri32(s + 0x21c));
            self.ram.wi32(s + 0x298, n);
            if n < 0 {
                self.ram.w32(s + 0x298, 0);
            }
            if self.ram.r16(s + 0x370) & 0xf0e0 != 0 {
                let v1 = self.ram.ri32(s + 0x298);
                if v1 != 0 {
                    let n = v1.wrapping_sub(self.ram.ri32(s + 0x21c));
                    self.ram.wi32(s + 0x298, n);
                    if n < 0 {
                        self.ram.w32(s + 0x298, 0);
                    }
                }
            }
            if self.ram.ri32(s + 0x298) < 0x800 && self.ram.r16(s + 0x376) & 0x40 != 0 {
                self.ram.w32(s + 0x13c, self.ram.r32(s + 0x13c) | 0x10000);
            }
            return NONE;
        }
        if v1 != 0 {
            return NONE;
        }
        let mut dir = self.ram.r32(HELD_DIR);
        if self.ram.r16(s + 0x36e) & 0x200 != 0 {
            // facing the other way: forward and back swapped
            let d = dir;
            dir &= 0xffff_afff;
            if d & 0x1000 != 0 {
                dir |= 0x4000;
            }
            if d & 0x4000 != 0 {
                dir |= 0x1000;
            }
        }
        if self.ram.r32(s + 0x128) & 0x20000 != 0 {
            if self.ram.r32(s + 0x13c) & 0x10000 != 0 {
                self.ram.w32(ALT, 0x1e);
                return NONE;
            }
            let m = match dir {
                0x2000 => 0x73,
                0x1000 => 0x76,
                0x4000 => 0x75,
                0x8000 => 0x74,
                _ => 0x71,
            };
            self.ram.w32(MOVE, m);
        } else {
            if self.ram.r32(s + 0x13c) & 0x10000 != 0 {
                self.ram.w32(ALT, 0x1f);
                return NONE;
            }
            let m = match dir {
                0x2000 => 0x79,
                0x1000 => 0x7c,
                0x4000 => 0x7b,
                0x8000 => 0x7a,
                _ => 0x77,
            };
            self.ram.w32(MOVE, m);
        }
        NONE
    }

    /// 0x135454: the decision in a cancellable state (0x128 & 0x1000): the move table's command match (0x133fcc)
    /// when the state allows it (0x2800 bits 0x2000, or 0x800 / 0x2800 without 0x4000): its move, else -2.
    pub(crate) fn f_135454(&mut self, a0: u32) -> u32 {
        let s = a0;
        let v1 = self.ram.r32(s + 0x128);
        if v1 & 0x40_0000 != 0 {
            return NONE;
        }
        let k = v1 & 0x2800;
        if k == 0x2000 {
            self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x4000);
            let r = self.f_133fcc(s);
            return if (r as i32) < 0 { NONE } else { r };
        }
        if k != 0x800 && k != 0x2800 {
            return NONE;
        }
        if self.ram.r32(s + 0x128) & 0x4000 != 0 {
            return NONE;
        }
        self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x4000);
        let r = self.f_133fcc(s);
        if (r as i32) < 0 {
            NONE
        } else {
            r
        }
    }

    /// 0x135500: the decision while running (0x128 & 0x200): 1 (stop) when the run's button or direction is let go;
    /// else the run's heading (0x1d4 = 0x194 + 0x1a0, 16 bits, turned half round when holding back or facing
    /// away) and its speed 1.5 when holding up or back: -2.
    pub(crate) fn f_135500(&mut self, a0: u32) -> u32 {
        let s = a0;
        self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x1000_4000);
        if self.ram.r16(s + 0x370) & 8 != 0 {
            return 1;
        }
        let v1 = self.ram.r32(s + 0x220);
        if v1 == 0x1f && self.ram.r32(HELD_DIR) & 0x4000 == 0 && self.ram.r16(s + 0x36e) & 2 == 0 {
            return 1;
        }
        if v1 == 0x1e && self.ram.r32(HELD_DIR) & 0x1000 == 0 && self.ram.r16(s + 0x36e) & 1 == 0 {
            return 1;
        }
        let h = self.ram.ri32(s + 0x194).wrapping_add(self.ram.ri32(s + 0x1a0)) as i16 as i32;
        self.ram.wi32(s + 0x1d4, h);
        self.ram.w32(s + 0x1dc, 0);
        self.ram.w32(s + 0x1d8, 0);
        if self.ram.r32(HELD_DIR) & 0xa000 != 0 {
            self.ram.wf32(s + 0x1d8, 1.5);
        }
        if self.ram.r32(HELD_DIR) & 0x8000 != 0 {
            self.ram.wi32(s + 0x1d4, self.ram.ri32(s + 0x1d4).wrapping_add(0x8000));
        }
        if self.ram.r32(HELD_DIR) & 0x200 != 0 {
            self.ram.wi32(s + 0x1d4, self.ram.ri32(s + 0x1d4).wrapping_add(0x8000));
        }
        NONE
    }

    /// 0x1355fc: the decision while crouching (0x128 & 0x400): the crouch's move by the held direction (6, 0x1a..
    /// 0x1c) when the crouch is held, or the crouch's end (0x228 = 6); then the command match while in move 6.
    pub(crate) fn f_1355fc(&mut self, a0: u32) -> u32 {
        let s = a0;
        let v1 = self.ram.r32(s + 0x128);
        if v1 & 8 != 0 {
            if v1 & 2 != 0 {
                let d = self.ram.r32(HELD_DIR);
                if d != 0x2000 {
                    let m = match d {
                        0x1000 => 0x1a,
                        0x3000 => 0x1b,
                        0x9000 => 0x1c,
                        _ => 6,
                    };
                    self.ram.w32(MOVE, m);
                }
                if self.ram.r32(s + 0x12c) & 0x0180_0000 != 0 {
                    self.ram.w32(MOVE, 6);
                }
            }
            self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x4000);
        } else if self.ram.r32(HELD_DIR) != 0x2000 {
            self.ram.w32(s + 0x228, 6);
        }
        if self.ram.r16(s + 0x370) & 8 != 0 {
            self.ram.w32(MOVE, 0x3c);
        }
        if self.ram.ri32(s + 0x220) != 6 {
            return NONE;
        }
        let r = self.f_133fcc(s);
        if (r as i32) < 0 {
            NONE
        } else {
            r
        }
    }

    /// 0x1356f8: the decision in state 0x20: move 1 (stand) unless 0x36e & 0x4000: -2.
    pub(crate) fn f_1356f8(&mut self, a0: u32) -> u32 {
        if self.ram.r16(a0 + 0x36e) & 0x4000 == 0 {
            self.ram.w32(MOVE, 1);
        }
        NONE
    }

    /// 0x135714: the decision when standing free: airborne (0x15c - 0x184 > 10) gives the fall (0x220 = 0x22);
    /// else the command match, the beast change (0xbd / 0xbe), the dash and the throw escapes, the walk and the
    /// crouch by the held and pressed directions (move 2, 3, 4, 7, 0xb, 0xd, 0xe, 0x11, 0x13, 0x1e, 0x1f, 0x39..0x3b).
    pub(crate) fn f_135714(&mut self, a0: u32) -> u32 {
        let s = a0;
        self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x1000_0000);
        if self.ram.r32(s + 0x130) & 1 != 0 {
            return NONE;
        }
        let h = self.f_1ea918(self.ram.rf32(s + 0x15c) - self.ram.rf32(s + 0x184));
        let c = self.f_1e9a78(h, TEN);
        if (c as i32) > 0 && self.ram.r32(s + 0x128) & 0x4010_1800 == 0 {
            self.ram.w32(s + 0x220, 0x22);
            self.ram.wi32(s + 0x224, -1);
            return self.ram.r32(MOVE);
        }
        self.ram.w32(MOVE, 1);
        if self.ram.ri32(s + 0x2a4) > 0 {
            return 1;
        }
        if self.ram.ri32(s + 0x298) > 0 {
            self.ram.w32(s + 0x298, 0);
        }
        self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x4000);
        let r = self.f_133fcc(s);
        if (r as i32) >= 0 {
            return r;
        }
        if self.ram.r16(s + 0x36e) & 8 != 0 {
            if self.ram.r32(s + 0x130) & 0x10000 == 0 && self.ram.r16(s + 0x374) & 0x20 != 0 && self.ram.r16(s + 0x12) & 0xf0 == 0 {
                if self.f_13d6a0(s) == 0 {
                    return 0xbd;
                }
                self.f_13ea54(s);
                self.f_138960(s);
                if self.ram.ri16(s + 0xa) == 0 {
                    self.f_11f58c(self.ram.ri16(s + 4) as i32 as u32, 0x3c, 1, 0x3c, 0xff);
                }
                self.f_1337f0(s, 4);
                return 0xbe;
            }
            if self.ram.r32(PRESSED_DIR) & 0x4000 != 0 {
                self.ram.w32(MOVE, 0x11);
                return 0x11;
            }
        }
        if self.ram.r16(s + 0x36e) & 0x10 != 0 {
            if self.ram.r32(s + 0x124) & 1 != 0 || self.ram.r32(HELD_DIR) & 0x8000 != 0 {
                let opp = self.ram.r32(s + 0x24);
                let mut check_hold = true;
                if self.ram.ri32(opp + 0x128) < 0 && self.ram.ri32(opp + 0x274) < self.ram.ri32(opp + 0x21c).wrapping_mul(10) && self.ram.ri32(opp + 0x278) <= 0 {
                    let d = self.f_1ea918(self.ram.rf32(opp + 0x1a8));
                    let c = self.f_1e9a78(d, self.ram.r64(0x001f_e920));
                    if (c as i32) <= 0 {
                        let m = if self.ram.r32(HELD_DIR) & 0x4000 != 0 {
                            0x3b
                        } else if self.ram.r32(self.ram.r32(s + 0x24) + 0x134) & 0x100 != 0 {
                            0x39
                        } else {
                            0x3a
                        };
                        self.ram.w32(MOVE, m);
                        if self.ram.r16(s + 0x36e) & 8 != 0 {
                            return self.ram.r32(MOVE);
                        }
                        check_hold = false;
                    }
                }
                if check_hold && self.ram.r16(s + 0x36e) & 8 != 0 {
                    self.ram.wi32(s + 0x224, -1);
                    let m = if self.ram.r32(HELD_DIR) & 0x4000 == 0 { 0x39 } else { 0x3b };
                    self.ram.w32(MOVE, m);
                    return self.ram.r32(MOVE);
                }
            }
            if self.ram.r32(HELD_DIR) & 0xc000 == 0 {
                return NONE;
            }
        }
        match self.ram.r32(HELD_DIR) {
            0x6000 => self.ram.w32(MOVE, 0xd),
            0x2000 => self.ram.w32(MOVE, 2),
            0x4000 => self.ram.w32(MOVE, 0xb),
            0x8000 => {
                if self.ram.r32(s + 0x12c) & 0x10_0000 != 0 {
                    self.ram.wi32(s + 0x224, -1);
                }
                self.ram.w32(MOVE, 3);
            }
            0xc000 => {
                if self.ram.r32(s + 0x12c) & 0x10_0000 != 0 {
                    self.ram.wi32(s + 0x224, -1);
                }
                self.ram.w32(MOVE, 0xe);
            }
            _ => {}
        }
        let e = self.ram.r32(PRESSED_DIR);
        if e == 0x4000 {
            if self.ram.r32(s + 0x130) & 0x8000 == 0 {
                self.ram.w32(MOVE, 0x1f);
                return 0x1f;
            }
        } else {
            if e == 0x2000 {
                self.ram.w32(MOVE, 4);
                self.ram.w32(s + 0x228, 5);
            } else if e == 0x8000 {
                self.ram.w32(MOVE, 7);
            }
            if self.ram.r32(s + 0x130) & 0x8000 == 0 && self.f_13e1e0(s) != 0 {
                self.ram.w32(MOVE, 0x1e);
                return 0x1e;
            }
        }
        if self.ram.r32(HELD_DIR) & 0x1000 != 0 {
            self.ram.w32(MOVE, 0x13);
            return 0x13;
        }
        if self.ram.r16(s + 0x370) & 1 != 0 {
            self.ram.w32(MOVE, 0x1e);
            return 0x1e;
        }
        if self.ram.r16(s + 0x370) & 2 != 0 {
            self.ram.w32(MOVE, 0x1f);
            return 0x1f;
        }
        NONE
    }

    /// 0x135b38: the attack decision after the state's own: the throw counter (0x21), the hit-stop and down states
    /// (-2), the combo chain's next link from the queue at 0x792.. (alternative + 0x8090), the beast change and the
    /// guard cancel during a hit (0x2a4 = 0xa00), the cancels and the attacks by state and buttons (into the
    /// alternative 0x20df54), the beast change (0xbd / 0xbe, 0xb7). The result: a move or -2.
    pub(crate) fn f_135b38(&mut self, a0: u32) -> u32 {
        let s = a0;
        let mut chain_hit = false;
        if self.ram.ri32(s + 0x128) < 0 && self.ram.r32(s + 0x278) == self.ram.r32(s + 0x21c) {
            let pass = self.ram.r32(s + 0x134) & 0x8000_0000 != 0 || self.ram.r32(s + 0x818) & 0x10 != 0;
            if pass && self.ram.r32(s + 0x134) & 2 == 0 {
                chain_hit = self.ram.r32(s + 0x13c) & 0x8000 == 0;
            }
        }
        if self.ram.r16(s + 0x12) & 0xf0 != 0 || self.ram.r32(s + 0x818) & 0x100 != 0 {
            let a0v = self.ram.r32(s + 0x128);
            if (a0v as i32) < 0
                && self.ram.ri32(s + 0x278) >= self.ram.ri32(s + 0x21c)
                && self.ram.r64(s + 0x128) & 0x80_0000_0800 == 0
                && self.ram.r32(self.ram.r32(s + 0x24) + 0x128) & 0x0200_0080 != 0
                && a0v & 0x0100_0000 == 0
                && self.ram.r32(s + 0x134) & 2 == 0
                && self.ram.r32(s + 0x13c) & 0x8000 == 0
                && self.ram.r16(s + 0x370) & 0x1000 != 0
            {
                self.f_1317b8(s, 0xffff_ffe0, 0);
                self.ram.w32(MOVE, 0x21);
                return 0x21;
            }
        }
        if self.ram.r32(s + 0x128) & 0x4_0000 != 0 || self.ram.r32(s + 0x128) & 0x40 != 0 || self.ram.r32(s + 0x128) & 0x8000 != 0 {
            return NONE;
        }
        if self.ram.r64(s + 0x128) & 0x8008_0000 == 0x8_0000 {
            return NONE;
        }
        if self.ram.r32(s + 0x128) & 0x0100_0000 != 0 {
            if self.ram.ri32(s + 0x26c) < self.ram.ri32(s + 0x21c).wrapping_shl(3) {
                self.f_1337f0(s, 5);
            }
            return NONE;
        }
        let a0v = self.ram.r32(s + 0x128);
        if (a0v as i32) < 0 {
            // a hit landed: the chain
            if chain_hit {
                let k = self.ram.r16(s + 0x374) & 0xe8;
                if (k == 0xe0 || k == 0x68 || k == 0xa8) && self.ram.r16(s + 0x12) & 0xf0 == 0 {
                    return self.b135_beast_change(s);
                }
                if self.ram.ri16(s + 0x504) >= 0 && self.ram.r32(s + 0x500) & 0x20 != 0 {
                    if self.f_133d4c(s) != 0 {
                        return NONE;
                    }
                    let r = self.f_133704(s);
                    self.ram.w32(ALT, r);
                    if (r as i32) >= 0 {
                        return r;
                    }
                }
            }
            let i = self.ram.ri16(s + 0x7d2) as i32;
            let link = i != self.ram.ri16(s + 0x7d4) as i32 && self.ram.ri32(s + 0x278) > 0 && {
                let at = s.wrapping_add((i << 1) as u32) + 0x7b2;
                self.ram.ri32(s + 0x278) >= self.ram.ri16(at) as i32
            };
            if link {
                if self.f_133d4c(s) != 0 {
                    return NONE;
                }
                let i = self.ram.ri16(s + 0x7d2) as i32;
                let m = self.ram.ri16(s.wrapping_add((i << 1) as u32) + 0x792) as i32;
                self.ram.wi32(ALT, m);
                if i == self.ram.ri16(s + 0x7d6) as i32 {
                    self.ram.w16(s + 0x7d6, 0xffff);
                }
                let n = (self.ram.ri16(s + 0x7d2) as i32).wrapping_add(1);
                self.ram.w16(s + 0x7d2, n.wrapping_rem(16) as u16);
                self.ram.wi32(s + 0x224, -1);
                return self.ram.r32(ALT).wrapping_add(0x8090);
            }
            if self.ram.ri32(s + 0x274) <= 0 {
                return NONE;
            }
            if self.ram.r32(s + 0x12c) & 0x4_0080 != 0 {
                return NONE;
            }
            if self.ram.r32(s + 0x134) & 0x4000_2000 != 0x4000_2000 {
                return NONE;
            }
            if self.ram.r16(s + 0x370) & 8 == 0 {
                return NONE;
            }
            if self.ram.r32(s + 0x13c) & 0x8000 != 0 {
                self.f_133ba0(s, 0, 0);
            } else {
                self.f_138960(s);
                self.f_13ea54(s);
                self.f_13ea7c(s, 0);
            }
            let stand = self.ram.r32(s + 0x128) & 0x10 != 0;
            self.f_147b80();
            self.f_1317b8(s, 0xffff_ffe0, 0);
            self.ram.w32(s + 0x2a4, 0xa00);
            self.ram.w32(MOVE, if stand { 0xb } else { 1 });
            return NONE;
        }
        if a0v & 0x1000 != 0 {
            // a cancellable state
            if a0v & 0x40_0000 != 0 {
                return NONE;
            }
            if self.ram.r32(s + 0x7e8) & 0x2_0000 != 0 {
                if a0v & 0x2800 == 0 {
                    self.ram.wi32(ALT, self.ram.ri16(s + 0x7ec) as i32);
                    self.ram.w16(s + 0x7ec, 0xffff);
                }
            } else if self.ram.r32(s + 0x7e8) & 0x4_0000 != 0 {
                if self.ram.r32(s + 0x128) & 0x2800 == 0x2000 {
                    self.ram.w16(s + 0x7ec, 0xffff);
                }
            } else if self.ram.r32(s + 0x128) & 0x800 != 0 {
                let y = self.b135_bone_y(s, 3);
                let top = self.ram.rf32(s + 0x15c) + self.ram.rf32(s + 0x7f0);
                if y < top {
                    self.ram.wi32(ALT, self.ram.ri16(s + 0x7ec) as i32);
                    self.ram.w16(s + 0x7ec, 0xffff);
                }
            }
            let k = self.ram.r32(s + 0x128) & 0x2800;
            if k != 0x800 && k != 0x2800 {
                return NONE;
            }
            if self.ram.r16(s + 0x374) & 0x20 == 0 {
                return NONE;
            }
            if self.f_13d6a0(s) == 0 {
                return NONE;
            }
            if self.ram.r16(s + 0x12) & 0xf0 != 0 {
                return NONE;
            }
            if self.ram.ri16(s + 0xa) == 0 {
                self.f_11f58c(self.ram.ri16(s + 4) as i32 as u32, 0x3c, 1, 0x3c, 0xff);
            }
            self.f_1337f0(s, 4);
            self.ram.w32(ALT, 0x2e);
            return 0xbe;
        }
        let v1 = self.ram.r32(s + 0x128);
        if v1 & 0x400 != 0 {
            // crouching
            if v1 & 8 == 0 {
                if self.ram.r32(s + 0x128) & 2 == 0 {
                    return NONE;
                }
                self.b135_alt_by_button([6, 0x16, 0x26]);
                return NONE;
            }
            if v1 & 2 != 0 && self.ram.r32(HELD_DIR) & 0x2000 != 0 {
                if self.ram.r32(PRESSED) & 0x80 != 0 {
                    self.ram.w32(ALT, 7);
                    return NONE;
                }
                if self.ram.r32(PRESSED) & 0x40 != 0 {
                    self.ram.w32(ALT, 0x17);
                    return NONE;
                }
                if self.ram.r16(s + 0x374) & 0x20 == 0 {
                    return NONE;
                }
                if self.ram.r16(s + 0x12) & 0xf0 != 0 {
                    self.ram.w32(ALT, 0x27);
                    return NONE;
                }
                if self.f_13d6a0(s) == 0 {
                    return NONE;
                }
                self.f_1337f0(s, 4);
                self.ram.w32(ALT, 0x27);
                return 0xb7;
            }
        } else if self.ram.r32(s + 0x128) & 0x20 != 0 {
            self.b135_alt_by_button([0xa, 0x1a, 0x2a]);
            return NONE;
        }
        if self.ram.ri16(s + 0x504) >= 0 {
            let r = self.f_133704(s);
            self.ram.w32(ALT, r);
            if (r as i32) >= 0 {
                return r;
            }
        }
        if self.ram.r32(HELD_DIR) & 0x4000 != 0 {
            let codes = if self.ram.r32(s + 0x12c) & 0x40_0000 != 0 {
                [0xc, 0x1c, 0x2c]
            } else if self.ram.r32(HELD_DIR) & 0x2000 != 0 {
                [4, 0x14, 0x24]
            } else if self.ram.r32(HELD_DIR) & 0x8000 != 0 {
                [5, 0x15, 0x25]
            } else {
                [3, 0x13, 0x23]
            };
            self.b135_alt_by_button(codes);
            if self.ram.r32(s + 0x12c) & 0x800 != 0 {
                let d = self.f_1ea918(self.ram.rf32(s + 0x1a8));
                let c = self.f_1e9a78(d, self.ram.r64(0x001f_e928));
                if (c as i32) < 0 && self.ram.r16(s + 0x374) & 0x4000 != 0 {
                    self.b135_alt_by_button([0x30, 0x31, 0x32]);
                }
            }
        } else {
            let codes = if self.ram.r32(s + 0x12c) & 0x40_0000 != 0 {
                [0xb, 0x1b, 0x2b]
            } else if self.ram.r32(HELD_DIR) & 0x2000 != 0 {
                [1, 0x11, 0x21]
            } else if self.ram.r32(HELD_DIR) & 0x8000 != 0 {
                [2, 0x12, 0x22]
            } else {
                [0, 0x10, 0x20]
            };
            self.b135_alt_by_button(codes);
        }
        if self.ram.r16(s + 0x374) & 0x20 == 0 {
            return NONE;
        }
        if self.ram.r16(s + 0x12) & 0xf0 != 0 {
            return NONE;
        }
        self.b135_beast_change(s)
    }

    /// 0x1364fc: the fighter's next move from the pad: the pad words latched (0x20df58.. 0x20df68), the throws, the
    /// reversals and the special states first (0x1340fc, 0x134320, 0x134944), then the state's own decision (0x1349c4,
    /// 0x134da0, 0x135290, 0x135454, 0x135500, 0x1355fc, 0x1356f8, 0x135714, the dash's and the hit-stop's), the fall
    /// when airborne, then the attacks (0x135b38). The result: the move (the alternative + 0x90 when only that).
    pub(crate) fn f_1364fc(&mut self, a0: u32) -> u32 {
        let s = a0;
        self.ram.wi32(MOVE, -1);
        self.ram.wi32(ALT, -1);
        self.ram.w32(HELD_DIR, self.ram.r16(s + 0x36e) as u32 & 0xf000);
        self.ram.w32(PRESSED_DIR, self.ram.r16(s + 0x376) as u32 & 0xf000);
        let mask = if self.ram.r16(s + 0x12) & 0xf0 != 0 { 0xf8 } else { 0xd8 };
        self.ram.w32(PRESSED, self.ram.r16(s + 0x374) as u32 & mask);
        self.ram.w32(HELD, self.ram.r16(s + 0x370) as u32 & mask);
        if self.ram.r16(s + 0x370) & 8 != 0 {
            self.f_13e06c(s + 0x2bc);
            self.ram.w16(s + 0x376, 0);
            self.ram.w32(PRESSED_DIR, 0);
        }
        let mut s1 = 0;
        if self.ram.r32(s + 0x128) & 0xc000_0000 == 0 {
            s1 = self.f_133d4c(s);
        }
        if self.ram.r16(s + 0x12) & 0xf0 == 0 {
            self.ram.w32(PRESSED, self.ram.r32(PRESSED) & 0xffff_ffdf);
            self.ram.w32(HELD, self.ram.r32(HELD) & 0xffff_ffdf);
        }
        let v1 = self.ram.ri32(s + 0x2a4);
        if v1 > 0 {
            let n = v1.wrapping_sub(self.ram.ri32(s + 0x21c));
            self.ram.wi32(s + 0x2a4, n);
            if n < 0 {
                self.ram.w32(s + 0x2a4, 0);
            }
        }
        if self.f_1462d8() != 0 {
            self.f_13ea54(s);
            self.f_138960(s);
        }
        let r = self.f_1340fc(s);
        if (r as i32) >= -1 {
            return r;
        }
        let r = self.f_134320(s);
        if (r as i32) >= -1 {
            return r;
        }
        let r = self.f_134944(s);
        if (r as i32) >= -1 {
            return r;
        }
        // the state's own decision (-2: none, go on to the fall and the attacks)
        let r: u32 = 'state: {
            if self.ram.r64(s + 0x128) & 0x0200_0000_1000_0000 != 0 {
                break 'state self.f_1349c4(s).v0(NONE);
            }
            let v1 = self.ram.r32(s + 0x128);
            if v1 & 0x4_0000 != 0 || v1 & 0x40 != 0 {
                break 'state NONE;
            }
            if v1 & 0x0600_0000 != 0 {
                break 'state self.f_134da0(s).v0(NONE);
            }
            if self.ram.r32(s + 0x128) & 0x3_0000 != 0 && self.ram.r32(s + 0x130) & 0x20 == 0 {
                break 'state self.f_135290(s);
            }
            let a0v = self.ram.r32(s + 0x128);
            if a0v & 0x10_0000 != 0 {
                break 'state NONE;
            }
            if a0v & 0x8000 != 0 {
                // dashing
                if self.ram.r32(self.ram.r32(s + 0x24) + 0x128) & 0x4000_0000 != 0 {
                    break 'state NONE;
                }
                if self.ram.r32(s + 0x818) & 0x80 != 0 && a0v & 0x100 != 0 {
                    let end = (self.ram.ri16(0x001f_4bae) as i32).wrapping_mul(self.ram.ri32(s + 0x21c));
                    if self.ram.ri32(s + 0x23c) == end {
                        self.ram.w32(MOVE, 0x3e);
                        self.ram.w32(s + 0x1dc, 0x3f70_0000);
                        let f1 = self.ram.rf32(s + 0x1cc);
                        let f2 = self.ram.rf32(s + 0x1d8);
                        let f0 = if f1 < 0.0 { f2 - f1 } else { f2 + self.ram.rf32(s + 0x1cc) };
                        self.ram.wf32(s + 0x1d8, f0);
                        self.ram.w32(s + 0x1cc, 0);
                        return self.ram.r32(MOVE);
                    }
                }
                if self.ram.r32(s + 0x818) & 0x40 == 0 {
                    break 'state NONE;
                }
                let a0v = self.ram.r32(s + 0x128);
                if a0v & 0x11 == 0 {
                    break 'state NONE;
                }
                let end = (self.ram.ri16(0x001f_4bae) as i32).wrapping_mul(self.ram.ri32(s + 0x21c));
                if self.ram.ri32(s + 0x23c) != end {
                    break 'state NONE;
                }
                self.ram.w32(MOVE, if a0v & 0x10 != 0 { 0xb } else { 1 });
                return self.ram.r32(MOVE);
            }
            let v1 = self.ram.r32(s + 0x128);
            if v1 & 0x8_0000 != 0 || v1 & 0x0100_0000 != 0 || (v1 as i32) < 0 {
                break 'state NONE;
            }
            if v1 & 0x1000 != 0 {
                break 'state self.f_135454(s);
            }
            if self.ram.r32(s + 0x128) & 0x200 != 0 {
                break 'state self.f_135500(s);
            }
            if self.ram.r32(s + 0x128) & 0x400 != 0 {
                break 'state self.f_1355fc(s);
            }
            if self.ram.r32(s + 0x128) & 0x20 != 0 {
                break 'state self.f_1356f8(s);
            }
            if self.ram.r32(s + 0x128) & 0x20_0000 != 0 {
                return self.ram.r32(MOVE);
            }
            self.f_135714(s)
        };
        if (r as i32) >= -1 {
            return r;
        }
        let h = self.f_1ea918(self.ram.rf32(s + 0x15c) - self.ram.rf32(s + 0x184));
        let c = self.f_1e9a78(h, TEN);
        if (c as i32) > 0 && self.ram.r32(s + 0x128) & 0xc010_1840 == 0 {
            self.ram.w32(s + 0x220, 0x22);
            self.ram.wi32(s + 0x224, -1);
            return self.ram.r32(MOVE);
        }
        if s1 != 0 && self.ram.r32(s + 0x12c) & 0x1000_0000 != 0 {
            self.ram.wi32(s + 0x224, -1);
        }
        if self.ram.r32(s + 0x130) & 0x1_0000 == 0 {
            if self.ram.ri32(s + 0x2a4) > 0 {
                return self.ram.r32(MOVE);
            }
            let r = self.f_135b38(s);
            if (r as i32) >= -1 {
                return r;
            }
        }
        let alt = self.ram.ri32(ALT);
        if alt < 0 {
            self.ram.r32(MOVE)
        } else {
            alt.wrapping_add(0x90) as u32
        }
    }

    /// 0x136c78: the fighter's frame begun (a1: a new round's start): the beast form's end (0x12 cleared) or kept,
    /// the frame flags (0x0 & 0x6007), the per-frame resets (input, motion, collision, effects), the push forces
    /// cleared (0x137598), the form made current (0x1338f0, the phase 7's forced change), the last-fighter flag
    /// (0x4000), the hit slots 0x7f4..0x810 cleared to -1, the frame's started flag (4).
    pub(crate) fn f_136c78(&mut self, a0: u32, a1: u32) {
        let s0 = a0;
        let s1 = a1;
        if s1 == 0 {
            self.ram.w16(s0 + 0x12, 0);
        } else if self.ram.r32(s0 + 0x13c) & 0x8000 != 0 {
            if (self.ram.ri16(s0 + 0x12) as i32) / 16 != 3 {
                self.ram.w32(s0 + 0x268, 0);
                self.ram.w32(s0 + 0x264, 0);
                self.ram.w16(s0 + 0x12, 0);
            } else {
                self.f_133ba0(s0, 0x13, 0);
            }
        }
        self.ram.w32(s0, self.ram.r32(s0) & 0x6007);
        self.f_13e100(s0);
        self.f_1310d8(s0);
        self.f_13d674(s0, s1);
        self.f_13bbb4(s0);
        self.f_1398b0(s0);
        if self.ram.r32(s0) & 4 == 0 {
            self.f_13898c(s0, 0);
            self.f_13eaac(s0, s1);
            self.f_13eab4();
            self.ram.w16(s0 + 0x14, 0);
        }
        self.f_137598(s0);
        if (self.ram.ri16(s0 + 0x12) as i32) / 16 == 3 {
            self.f_133ba0(s0, 0x13, 0);
        } else {
            self.f_1338f0(s0, 0xffff_ffff);
        }
        let phase = self.ram.r32(PHASE);
        if phase == 7 {
            self.ram.w32(s0 + 0x264, 0x3bff);
            self.ram.w32(s0 + 0x818, 8);
            self.f_1338f0(s0, 0x11);
        }
        if (self.ram.ri16(s0 + 0x14) as i32 + 1) >= self.ram.ri16(0x001f_52c2) as i32 {
            self.ram.w32(s0, self.ram.r32(s0) | 0x4000);
        }
        self.ram.w32(s0 + 0x118, 0);
        self.ram.w32(s0 + 0x11c, 0);
        self.ram.w32(s0 + 0x120, 0);
        for k in 0..8 {
            self.ram.wi32(s0 + 0x7f4 + k * 4, -1);
        }
        self.ram.w32(s0 + 0x814, 0);
        self.ram.w32(s0, self.ram.r32(s0) | 4);
    }

    /// 0x136e58: the fighter's input stage: the measures against the opponent (0x13794c), the pad read for the
    /// controller (0x139964) and its commands (0x13e51c), the buffers and the AI, then flag 0x200 cleared.
    pub(crate) fn f_136e58(&mut self, a0: u32) {
        let s0 = a0;
        self.f_13794c(s0);
        let pad = self.f_139964(s0, 0, 0).v0(0);
        self.f_13e51c(s0, pad & 0xffff);
        self.f_13e20c(s0);
        self.f_13e3b0(s0);
        self.f_1311b8(s0);
        self.f_138994(s0);
        self.f_13eabc(s0);
        self.ram.w32(s0, self.ram.r32(s0) & 0xffff_fdff);
    }

    /// 0x136ee8: the fighter's logic stage: the hit reactions (0x139438), the move decision (0x13d86c), the facing
    /// (0x137b7c), the state updates, then the move started with the frame's old flags (0x1321a0).
    pub(crate) fn f_136ee8(&mut self, a0: u32) {
        let s0 = a0;
        let s2 = self.ram.r32(s0 + 0x12c);
        self.f_139438(s0);
        let s1 = self.f_13d86c(s0);
        self.f_137b7c(s0);
        self.f_1312ec(s0);
        self.f_131450(s0);
        self.f_1314f4(s0);
        self.f_1321a0(s0, s2, s1);
    }

    /// 0x136f74: the fighter's motion stage: the motion stepped, the physics, the push forces (0x137df4) given to
    /// the model (0x137600), then flag 0x400 cleared.
    pub(crate) fn f_136f74(&mut self, a0: u32) {
        let s0 = a0;
        self.f_1319b4(s0);
        self.f_13dd9c(s0);
        self.f_138254(s0);
        self.f_137df4(s0);
        self.f_137600(s0);
        self.ram.w32(s0, self.ram.r32(s0) & 0xffff_fbff);
    }

    /// 0x136fe0: the fighter's pose stage: the model posed, its position relative to the model's root (0x1376b4),
    /// the effects attached (0x13bf40).
    pub(crate) fn f_136fe0(&mut self, a0: u32) {
        self.f_16eb68(self.ram.r32(a0 + 0x110));
        self.f_1376b4(a0);
        self.f_13bf40(a0);
    }

    /// 0x137020: the fighters' contact stage, once per pair (flag 0x400 on both): the pushes and the bodies'
    /// collision both ways, the hits, the throws and the clashes; then the position and the measures (0x1376f8)
    /// and the bounds (0x133570).
    pub(crate) fn f_137020(&mut self, a0: u32) {
        let s0 = a0;
        let v1 = self.ram.r32(s0 + 0x24);
        if v1 != 0 && self.ram.r32(v1 + 0x110) != 0 && self.ram.r32(s0) & 0x400 == 0 && self.ram.r32(v1) & 0x400 == 0 {
            self.ram.w32(s0, self.ram.r32(s0) | 0x400);
            self.ram.w32(v1, self.ram.r32(v1) | 0x400);
            self.f_1380fc(s0);
            self.f_1380fc(self.ram.r32(s0 + 0x24));
            self.f_1384e0(s0);
            self.f_1384e0(self.ram.r32(s0 + 0x24));
            self.f_13bc1c(s0);
            self.f_13c0c4(s0);
            self.f_13cde0(s0);
        }
        self.f_1376f8(s0);
        self.f_133570(s0);
    }

    /// 0x1370f4: nothing.
    pub(crate) fn f_1370f4(&mut self) {}

    /// 0x1370fc: the character's own frame step: by the character of the fighter's side (the half-words at
    /// 0x1f4b7c / 0x1f4b7e for sides 0 / 1, 0 else) through the table at 0x1fe960 (17 cases, 0, 1, 15, 16 none).
    pub(crate) fn f_1370fc(&mut self, a0: u32) {
        let s0 = a0;
        let mut ch = 0u32;
        if self.ram.ri16(s0 + 4) == 0 {
            ch = self.ram.ri16(0x001f_4b7c) as i32 as u32;
        }
        if self.ram.ri16(s0 + 4) == 1 {
            ch = self.ram.ri16(0x001f_4b7e) as i32 as u32;
        }
        match ch {
            2 => self.f_13861c(s0),
            3 => {
                self.f_13e710(s0);
                self.f_13e74c(s0);
            }
            4 => self.f_13875c(s0),
            5 => {
                self.f_13f064(s0);
                self.f_13f0c4(s0);
                self.f_13f094(s0);
            }
            6 => self.f_138f20(s0),
            7 => {
                for k in 0..6 {
                    self.f_13266c(s0, k);
                }
                self.f_1798a0(self.ram.r32(s0 + 0x114));
            }
            8 => {
                self.f_132538(s0);
                self.f_1325f4(s0);
            }
            9 => self.f_132570(s0),
            10 => self.f_13de0c(s0),
            11 => self.f_13d11c(s0),
            // a2 is whatever the caller left: the callee is empty
            12 => self.f_1399b4(s0, 0, 0),
            13 => {
                self.f_1798a0(self.ram.r32(s0 + 0x114));
                self.f_178868(self.ram.r32(s0 + 0x114));
            }
            14 => self.f_1328e4(s0),
            _ => {}
        }
    }

    /// 0x1372e0: a fighter's record released: its four effect slots' models, sounds and effects (0x34.. per 0x38),
    /// the attached effects (0x13bc14), the shadow effect (0x150), the controller's link (0x18 + 0x28) and its
    /// place in the fighter table.
    pub(crate) fn f_1372e0(&mut self, a0: u32) {
        let s1 = a0;
        for i in 0..4u32 {
            let b = s1 + i * 0x38;
            let a = self.ram.r32(b + 0x34);
            if a != 0 {
                self.f_18e504(a);
                self.f_16e24c(self.ram.r32(b + 0x34));
            }
            let a = self.ram.r32(b + 0x3c);
            if a != 0 {
                self.f_16e24c(a);
            }
            let a = self.ram.r32(b + 0x40);
            if a != 0 {
                self.f_123424(0x001f_4e78, a);
            }
            let a = self.ram.r32(b + 0x44);
            if a != 0 {
                self.f_125e14(a, 0x001f_50c0);
            }
            let a = self.ram.r32(b + 0x48);
            if a != 0 {
                self.f_125e14(a, 0x001f_50c0);
            }
            let a = self.ram.r32(b + 0x4c);
            if a != 0 {
                self.f_125e14(a, 0x001f_5090);
            }
        }
        self.f_13bc14();
        let a = self.ram.r32(s1 + 0x150);
        if a != 0 {
            self.f_125e14(a, 0x001f_50c0);
        }
        let v = self.ram.r32(s1 + 0x18);
        if v != 0 {
            self.ram.w32(v + 0x28, 0);
        }
        let k = (self.ram.ri16(s1 + 4) as i32).wrapping_mul(4) as u32;
        self.ram.w32(FIGHTERS.wrapping_add(k), 0);
    }

    /// 0x137438: the a1-th (1-based, 0: the first) active fighter (flag 1) of the table other than a0: its record,
    /// 0 none.
    pub(crate) fn f_137438(&mut self, a0: u32, a1: u32) -> u32 {
        let mut n = 0i32;
        for i in 0..4u32 {
            let p = self.ram.r32(FIGHTERS + i * 4);
            if p == 0 || p == a0 || self.ram.r32(p) & 1 == 0 {
                continue;
            }
            n += 1;
            if a1 != 0 && n < a1 as i32 {
                continue;
            }
            return self.ram.r32(FIGHTERS + i * 4);
        }
        0
    }

    /// 0x1374b0: the a1-th (1-based, 0: the first) active fighter of the table whose opponent (0x24) is a0: its
    /// record, 0 none.
    pub(crate) fn f_1374b0(&mut self, a0: u32, a1: u32) -> u32 {
        let mut n = 0i32;
        for i in 0..4u32 {
            let p = self.ram.r32(FIGHTERS + i * 4);
            if p == 0 || p == a0 || self.ram.r32(p) & 1 == 0 || self.ram.r32(p + 0x24) != a0 {
                continue;
            }
            n += 1;
            if a1 != 0 && n < a1 as i32 {
                continue;
            }
            return self.ram.r32(FIGHTERS + i * 4);
        }
        0
    }

    /// 0x137534: the fighter's opponent set (0x24) with its side's word (0x20 = opponent + 0x1c, 0 none).
    pub(crate) fn f_137534(&mut self, a0: u32, a1: u32) {
        self.ram.w32(a0 + 0x24, a1);
        if a1 == 0 {
            self.ram.w32(a0 + 0x20, 0);
        } else {
            self.ram.w32(a0 + 0x20, self.ram.r32(a1 + 0x1c));
        }
    }

    /// 0x137550: the number of active fighters (flag 1) in the table.
    pub(crate) fn f_137550(&mut self) -> u32 {
        let mut n = 0u32;
        for i in 0..4u32 {
            let p = self.ram.r32(FIGHTERS + i * 4);
            if p != 0 {
                n = n.wrapping_add(self.ram.r32(p) & 1);
            }
        }
        n
    }

    /// 0x137598: the fighter's push forces and their state cleared (0x1b0..0x210).
    pub(crate) fn f_137598(&mut self, a0: u32) {
        for k in 0..25u32 {
            self.ram.w32(a0 + 0x1b0 + k * 4, 0);
        }
    }

    /// 0x137600: the frame's push (0x1f0) and turn (0x210) given to the fighter's model.
    pub(crate) fn f_137600(&mut self, a0: u32) {
        self.f_1704c4(self.ram.r32(a0 + 0x110), a0 + 0x1f0);
        self.f_1703a0(self.ram.r32(a0 + 0x110), self.ram.r32(a0 + 0x210));
    }

    /// 0x137638: the heading (16-bit angle) of the vector at a0 on the ground (x, z).
    pub(crate) fn f_137638(&mut self, a0: u32) -> u32 {
        let x = self.ram.rf32(a0);
        let z = self.ram.rf32(a0 + 8);
        self.f_120c5c(x, z)
    }

    /// 0x137658: the pitch (16-bit angle) of the vector at a0: of y against its length on the ground.
    pub(crate) fn f_137658(&mut self, a0: u32) -> u32 {
        let x = self.ram.rf32(a0);
        let mut f12 = x * x;
        let z = self.ram.rf32(a0 + 8);
        f12 += z * z;
        // sqrt.s (the EE takes the magnitude, never a NaN); the library's sqrtf only for a NaN
        let mut f0 = f12.abs().sqrt();
        if f0.is_nan() {
            f0 = self.f_1e59c8(f12);
        }
        self.f_120c5c(self.ram.rf32(a0 + 4), f0)
    }

    /// 0x1376b4: the fighter's root position from the model (0x170540) less its position (0x180): 0x200.
    pub(crate) fn f_1376b4(&mut self, a0: u32) {
        let s0 = a0;
        self.f_170540(self.ram.r32(s0 + 0x110), LOCAL_1376B4);
        let d = sub4(self.ram.rv4(LOCAL_1376B4), self.ram.rv4(s0 + 0x180));
        self.ram.wv4(s0 + 0x200, d);
    }

    /// 0x1376f8: the fighter's place against the stage: its position (0x180) and heading (0x194) from the model,
    /// the heading less the model's turn (0x190), the heading to the stage's centre (0x198) and the distance to it
    /// (0x19c), the "low" flag (0x12c & 0x40000) when its head, chest and hip are all below 40 under its ground.
    pub(crate) fn f_1376f8(&mut self, a0: u32) {
        let s1 = a0;
        let mut centre = [0.0f32, 0.0, 0.0, 1.0];
        centre[1] = self.f_145984();
        self.f_170540(self.ram.r32(s1 + 0x110), s1 + 0x180);
        let h = self.f_1704f4(self.ram.r32(s1 + 0x110));
        self.ram.w32(s1 + 0x194, h);
        let turn = self.ram.rf32(self.ram.r32(self.ram.r32(s1 + 0x110) + 0x14) + 0x7c) * self.ram.rf32(0x0020_bfa0);
        let t = turn as i32;
        self.ram.wi32(s1 + 0x190, (h as i32).wrapping_sub(t) as i16 as i32);
        let d = sub4(self.ram.rv4(s1 + 0x180), centre);
        self.ram.wv4(LOCAL_1376F8, d);
        let a = self.f_137638(LOCAL_1376F8);
        self.ram.wi32(s1 + 0x198, a.wrapping_sub(self.ram.r32(s1 + 0x194)) as i16 as i32);
        let d = self.ram.rv4(LOCAL_1376F8);
        self.ram.wf32(s1 + 0x19c, len3(d));
        let ground = self.ram.rf32(s1 + 0x15c);
        let y3 = self.b135_bone_y(s1, 3);
        let y14 = self.b135_bone_y(s1, 0x14);
        let y11 = self.b135_bone_y(s1, 0x11);
        self.ram.w32(s1 + 0x12c, self.ram.r32(s1 + 0x12c) & 0xfffb_ffff);
        for y in [y3, y14, y11] {
            let a = self.f_1ea918(y);
            let g = self.f_1ea918(ground);
            let b = self.f_1e94e8(g, FORTY);
            if (self.f_1e9a78(a, b) as i32) >= 0 {
                return;
            }
        }
        self.ram.w32(s1 + 0x12c, self.ram.r32(s1 + 0x12c) | 0x4_0000);
    }

    /// 0x13794c: the fighter's measures against its opponent: the push state cleared, the heading to the opponent
    /// less its own (0x1a0), the pitch to it (0x1a4), the height difference (0x1ac) and the ground distance between
    /// the two bodies' middles (halfway between parts 6 and 3; the stage's centre when the opponent has no model)
    /// (0x1a8).
    pub(crate) fn f_13794c(&mut self, a0: u32) {
        let s2 = a0;
        let s3 = self.ram.r32(s2 + 0x24);
        self.ram.w32(s2 + 0x1b0, self.ram.r32(s2 + 0x1b0) & 0xffff_fffc);
        self.ram.w32(s2 + 0x210, 0);
        self.ram.w32(s2 + 0x1f0, 0);
        self.ram.w32(s2 + 0x1f4, 0);
        self.ram.w32(s2 + 0x1f8, 0);
        self.ram.w32(s2 + 0x1fc, 0);
        let mut centre = [0.0f32, 0.0, 0.0, 1.0];
        centre[1] = self.f_145984();
        let mut other = if self.ram.r32(s3 + 0x110) != 0 {
            // the part indices of the fighter's own model, the matrices of the opponent's
            let i6 = self.f_16e40c(self.ram.r32(s2 + 0x110), 6);
            let m1 = self.ram.r32(s3 + 0x110);
            let i3 = self.f_16e40c(self.ram.r32(s2 + 0x110), 3);
            let p6 = (i6 << 6).wrapping_add(self.ram.r32(m1 + 0x1c)).wrapping_add(0x30);
            let p3 = (i3 << 6).wrapping_add(self.ram.r32(self.ram.r32(s3 + 0x110) + 0x1c)).wrapping_add(0x30);
            mid4(self.ram.rv4(p6), self.ram.rv4(p3))
        } else {
            centre
        };
        let i6 = self.f_16e40c(self.ram.r32(s2 + 0x110), 6);
        let m1 = self.ram.r32(s2 + 0x110);
        let i3 = self.f_16e40c(m1, 3);
        let p6 = (i6 << 6).wrapping_add(self.ram.r32(m1 + 0x1c)).wrapping_add(0x30);
        let p3 = (i3 << 6).wrapping_add(self.ram.r32(self.ram.r32(s2 + 0x110) + 0x1c)).wrapping_add(0x30);
        let mut own = mid4(self.ram.rv4(p6), self.ram.rv4(p3));
        let d = sub4(self.ram.rv4(s2 + 0x180), self.ram.rv4(s3 + 0x180));
        self.ram.wv4(LOCAL_13794C, d);
        let a = self.f_137638(LOCAL_13794C);
        self.ram.wi32(s2 + 0x1a0, a.wrapping_sub(self.ram.r32(s2 + 0x194)) as i16 as i32);
        let p = self.f_137658(LOCAL_13794C);
        self.ram.w32(s2 + 0x1a4, p);
        self.ram.wf32(s2 + 0x1ac, self.ram.rf32(s2 + 0x184) - self.ram.rf32(s3 + 0x184));
        other[1] = 0.0;
        own[1] = 0.0;
        self.ram.wf32(s2 + 0x1a8, len3(sub4(own, other)));
    }

    /// 0x137b7c: the fighter's facing: the "turned away" flags (0x12c: 0x400000 past a quarter, 0x400 past 60
    /// degrees, 0x100000 past 120) from the heading to the opponent (0x1a0) and the model's turn; the turn toward
    /// the opponent this frame (0x210, flag 0x1b0 & 2) at the state's turn speed, clamped; the turn's timer (0x1ec).
    pub(crate) fn f_137b7c(&mut self, a0: u32) {
        let s = a0;
        let mut turn = 0i32;
        let v1 = self.ram.r32(s + 0x12c) & 0xffaf_fbff;
        let h = self.ram.ri32(s + 0x1a0);
        self.ram.w32(s + 0x12c, v1);
        if h.wrapping_abs() > 0x4000 {
            self.ram.w32(s + 0x12c, v1 | 0x40_0000);
        }
        let f = self.ram.rf32(self.ram.r32(self.ram.r32(s + 0x110) + 0x14) + 0x7c) * self.ram.rf32(0x0020_bfa4);
        let mut a2 = (f as i32).wrapping_add(self.ram.ri32(s + 0x1a0)) as i16 as i32;
        if a2.wrapping_abs() > 0x2aaa {
            self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x400);
        }
        if a2.wrapping_abs() >= 0x5556 {
            self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) | 0x10_0000);
        }
        let opp = self.ram.r32(s + 0x24);
        'clamp: {
            if self.ram.r32(opp + 0x130) & 0x0400_0000 != 0 {
                break 'clamp;
            }
            let t0 = self.ram.r32(s + 0x12c);
            let lim;
            if t0 & 0x2_0000 != 0 {
                lim = div256(self.ram.ri32(s + 0x21c).wrapping_mul(0xb60));
                if t0 & 0x0800_0000 != 0 {
                    if !(self.ram.ri32(s + 0x1e0) < a2.wrapping_abs()) && self.ram.r32(s + 0x1b0) & 4 == 0 {
                        break 'clamp;
                    }
                    a2 = a2.wrapping_sub(0x8000) as i16 as i32;
                } else if !(a2.wrapping_abs() < self.ram.ri32(s + 0x1e0)) && self.ram.r32(s + 0x1b0) & 4 == 0 {
                    break 'clamp;
                }
            } else {
                let k = if self.ram.r32(s + 0x130) & 0x0200_0000 != 0 {
                    0x222
                } else if self.ram.r32(s + 0x130) & 0x0800_0000 != 0 && self.ram.r32(self.ram.r32(s + 0x24) + 0x128) & 0x0200_0000 != 0 {
                    0x5b0
                } else {
                    break 'clamp;
                };
                lim = div256(self.ram.ri32(s + 0x21c).wrapping_mul(k));
                if a2.wrapping_abs() > 0x2aaa {
                    if a2.wrapping_abs() < 0x5555 {
                        break 'clamp;
                    }
                    a2 = a2.wrapping_sub(0x8000) as i16 as i32;
                }
            }
            let neg = lim.wrapping_neg();
            turn = if a2 < neg {
                neg
            } else if lim < a2 {
                lim
            } else {
                a2
            };
        }
        let t = self.ram.ri32(s + 0x1ec);
        if t != 0 {
            let n = t.wrapping_sub(self.ram.ri32(s + 0x21c));
            self.ram.wi32(s + 0x1ec, n);
            if n <= 0 {
                self.ram.w32(s + 0x1ec, 0);
                self.ram.w32(s + 0x12c, self.ram.r32(s + 0x12c) & 0xfffd_ffff);
            }
        }
        if turn != 0 {
            self.ram.wi32(s + 0x210, turn);
            self.ram.w32(s + 0x1b0, self.ram.r32(s + 0x1b0) | 2);
        }
    }

    /// 0x137df4: the fighter's push forces: the knock-back (speed 0x1cc, its change 0x1d0, along the heading
    /// 0x190 + 0x210 + 0x1c8 through the sine table at gp - 0x7a1c) into the frame's push (0x1f0, 0x1f8), run toward
    /// 0 (clamped to +-1000); the vertical speed (0x1c0, its change 0x1c4 per frame step) into 0x1f4.
    pub(crate) fn f_137df4(&mut self, a0: u32) {
        let s = a0;
        let f1 = self.ram.rf32(s + 0x184) - self.ram.rf32(s + 0x15c);
        let mut f3 = self.ram.rf32(s + 0x1c0);
        let mut f4 = 0.0f32;
        let f5 = self.ram.rf32(s + 0x1c4);
        if f1 < 0.5 && -0.5 < f1 && f5 == 0.0 && f3 == 0.0 {
            return;
        }
        'push: {
            if self.ram.r32(s + 0x130) & 0x2000 != 0 {
                break 'push;
            }
            if f3 == 0.0 && f5 == 0.0 {
                break 'push;
            }
            let ang = self.ram.r32(s + 0x190).wrapping_add(self.ram.r32(s + 0x210)).wrapping_add(self.ram.r32(s + 0x1c8)).wrapping_add(2);
            let tbl = self.ram.r32(0x0020_c4d4);
            let f2 = self.ram.rf32(s + 0x1cc);
            let sn = self.ram.rf32((ang & 0xfffc).wrapping_add(tbl));
            self.ram.wf32(s + 0x1f0, -sn * f2 + self.ram.rf32(s + 0x1f0));
            let k = (((ang as i32) >> 2).wrapping_add(0x1000) as u32) & 0x3fff;
            let cs = self.ram.rf32((k << 2).wrapping_add(tbl));
            self.ram.wf32(s + 0x1f8, -cs * f2 + self.ram.rf32(s + 0x1f8));
            self.ram.w32(s + 0x1b0, self.ram.r32(s + 0x1b0) | 1);
            let stop;
            if 0.0 < f2 {
                let f0 = f2 + self.ram.rf32(s + 0x1d0);
                self.ram.wf32(s + 0x1cc, f0);
                let f0 = if f0 < -1000.0 {
                    -1000.0
                } else {
                    let f1 = self.ram.rf32(s + 0x1cc);
                    if 1000.0 < f1 {
                        1000.0
                    } else {
                        f1
                    }
                };
                stop = f0 < 0.0;
                self.ram.wf32(s + 0x1cc, f0);
            } else {
                let f1 = self.ram.rf32(s + 0x1cc);
                if !(f1 < 0.0) {
                    break 'push;
                }
                let f0 = f1 + self.ram.rf32(s + 0x1d0);
                self.ram.wf32(s + 0x1cc, f0);
                let f0 = if f0 < -1000.0 {
                    self.ram.wf32(s + 0x1cc, -1000.0);
                    -1000.0
                } else {
                    let f1 = self.ram.rf32(s + 0x1cc);
                    let v = if 1000.0 < f1 { 1000.0 } else { f1 };
                    self.ram.wf32(s + 0x1cc, v);
                    v
                };
                stop = 0.0 < f0;
            }
            if stop {
                self.ram.wf32(s + 0x1d0, 0.0);
                self.ram.wf32(s + 0x1cc, 0.0);
            }
        }
        let step = |m: &Self| f5 * (m.ram.ri32(s + 0x21c) as f32) * 0.003_906_25;
        if self.ram.r32(s + 0x130) & 0x800 == 0 && f3 <= 0.0 {
            f4 = f3;
            f3 = f4 + step(self);
            self.ram.wf32(s + 0x1c0, f3);
        } else if self.ram.r32(s + 0x130) & 0x1000 == 0 && 0.0 < f3 {
            f4 = f3;
            f3 = f4 + step(self);
            if 1000.0 < f3 {
                f3 = 1000.0;
            }
            self.ram.wf32(s + 0x1c0, f3);
        }
        if f4 != 0.0 {
            self.ram.wf32(s + 0x1f4, f4 + self.ram.rf32(s + 0x1f4));
            self.ram.w32(s + 0x1b0, self.ram.r32(s + 0x1b0) | 1);
        }
    }
}
