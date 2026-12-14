//! The PS2 game's code ported by address (engine addition, `prog`): the boot's system tasks.
//!
//! - 0x12a9a8: the boot's call (0x1bade0 with 0, its main loop's state 0 with 1) that makes the two tasks that run
//!   for the whole game: priority 2, update 0x12c3b4 (the battle manager's frame: its reset 0x12ac2c once, then the
//!   flow 0x12ccfc, every player record's frame 0x12f5f8 with the continue countdown, the records counted, the pads
//!   merged 0x12c940; the flow events, message 2, by the code at 0x1f528c), and priority 0x1e, update 0x12c568 (the
//!   screen fade 0x12c6c8 while 0x1f4270 asks for one, the pause 0x12ca78, the players' overlays 0x12f548 ->
//!   0x12ee8c: "PRESS START BUTTON", "CHALLENGER", the stage, the time, "CONTINUE? n", "GAME OVER", ...).
//! - 0x12c390 (a flow event sent), 0x12c154, 0x11cf80 (the pause flag), 0x1bb208 (the options applied at boot).
//!
//! Graphics as `bgfx` does them (GFX.md): the fade is 0x114eb8's rectangle, the texts go through 0x1ae8e0.
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::collapsible_match)]

use super::super::Machine;
use super::ps2_div;

/// The battle manager (the mode words, the flow, the players' records at +0x10c, 0x58 bytes each).
const BM: u32 = 0x001f_5288;
/// The program's globals block 0x1f4070 (+0x1a8 the main loop's state 0x1f4218, +0x1aa the screen's state
/// 0x1f421a, +0x200.. the fade).
const SYS: u32 = 0x001f_4070;
/// The small data's floats the overlays' scales come from (gp - 0x7f84 ..).
const GP: u32 = 0x0021_3ef0;

/// The system tasks' updates (`Machine::new` makes them through 0x12a9a8; the engine's screen flow keeps them).
const UPDATE_SYSTEM: u32 = super::super::ram_map::SYSTEM_TASKS[0].0;
const UPDATE_OVERLAYS: u32 = super::super::ram_map::SYSTEM_TASKS[1].0;

/// The float of the small data at gp - `off` (the overlays' text scales).
fn gp_scale(m: &Machine, off: u32) -> f32 {
    m.ram.rf32(GP.wrapping_sub(off))
}

impl Machine {
    /// 0x12a9a8: the system tasks by `a0`: 0 made (priority 2 update 0x12c3b4 and priority 0x1e update 0x12c568,
    /// each with 8 bytes of data, its state word 0, and run once at once by 0x124cf4); 1 the game mode (0x1f5294)
    /// cleared; 2 the flow event 0 sent (0x12c390) and the game mode cleared; other values nothing.
    pub(crate) fn f_12a9a8(&mut self, a0: u32) {
        match a0 as i32 {
            0 => {
                let t = self.f_1248ac(2, UPDATE_SYSTEM, 8);
                self.ram.w32(t, 0);
                self.f_124cf4(t);
                let t = self.f_1248ac(0x1e, UPDATE_OVERLAYS, 8);
                self.ram.w32(t, 0);
                self.f_124cf4(t);
            }
            1 => self.ram.w16(0x001f_5294, 0),
            2 => {
                self.f_12c390(0);
                self.ram.w16(0x001f_5294, 0);
            }
            _ => {}
        }
    }

    /// 0x12c390: the flow event `a0` sent: its code at 0x1f528c, then message 2 to every task (0x124d2c).
    pub(crate) fn f_12c390(&mut self, a0: u32) {
        self.ram.w32(0x001f_528c, a0);
        self.f_124d2c(2);
    }

    /// 0x12c3b4: the system task's update (data `a0`: +0 its state; message `a1`). Message 0: state 0 the battle
    /// manager reset (0x12ac2c) and on to state 1 at once; state 1 (unless the main loop is in its watch state 7)
    /// the flow's frame (0x12ccfc), each player record's frame (0x12f5f8), the records in state 2 counted
    /// (0x12be24 0) and the playing pads merged (0x12c940); 0xf0 kept; 0xf1 the task removed. A message with bit 2
    /// (a flow event, its code at 0x1f528c): 0 the task's state back to 0, 1 and 2 taken, 3 the flow word's 0x40
    /// (the quit), 4 the flow ended (0x12bbf0), 5 the records' flag 0x20 by 0x1f4228 (0x12c154); taken (1) for
    /// those, 0 else. Other messages: 0.
    pub(crate) fn f_12c3b4(&mut self, a0: u32, a1: u32) -> u32 {
        let s1 = BM;
        if a1 != 0 {
            if a1 & 2 == 0 {
                return 0;
            }
            match self.ram.r32(s1 + 4) {
                0 => {
                    self.ram.w32(a0, 0);
                    return 1;
                }
                1 | 2 => return 1,
                3 => {
                    self.ram.w32(s1, self.ram.r32(s1) | 0x40);
                    return 1;
                }
                4 => {
                    self.f_12bbf0();
                    return 1;
                }
                5 => {
                    let r = self.ram.r32(0x001f_4228);
                    self.f_12c154(r);
                    return 1;
                }
                _ => return 0,
            }
        }
        match self.ram.ri32(a0) {
            0 => {
                self.f_12ac2c(0);
                self.ram.w32(a0, self.ram.r32(a0).wrapping_add(1));
            }
            1 => {}
            0xf0 => {
                self.ram.w32(a0, 0xf0);
                return 0;
            }
            0xf1 => {
                self.f_1254ac(a0);
                return 0;
            }
            _ => return 0,
        }
        if self.ram.r8(0x001f_4218) == 7 {
            return 0;
        }
        self.f_12ccfc();
        let mut i = 0i32;
        while i < self.ram.ri16(s1 + 0x38) as i32 {
            let r = s1.wrapping_add((i as u32).wrapping_mul(0x58)).wrapping_add(0x10c);
            self.f_12f5f8(r);
            i += 1;
        }
        self.f_12be24(0);
        self.f_12c940();
        0
    }

    /// 0x12c154: in every player record playing (state 2) flag 0x20 set (`a0` non-zero) or cleared.
    pub(crate) fn f_12c154(&mut self, a0: u32) {
        let mut i = 0i32;
        while i < self.ram.ri16(BM + 0x38) as i32 {
            let r = BM + (i as u32) * 0x58 + 0x10c;
            if self.ram.ri16(r + 6) == 2 {
                let v = if a0 == 0 { self.ram.r16(r) & 0xffdf } else { self.ram.r16(r) | 0x20 };
                self.ram.w16(r, v);
            }
            i += 1;
        }
    }

    /// 0x12c568: the overlays task's update (data `a0`: +0 its state; any message `a1` ignored, 0). State 0 on to
    /// 1 at once; 1: the screen fade (0x12c6c8) while one is asked (0x1f4270); unless the main loop is in state 9
    /// or 7: the pause (0x12ca78), then with a game mode (0x1f5294), the screen shown (0x1f421a 1) and not screen 7
    /// (0x1f5296): the blend (0x11176c 0 5) and alpha test (0x111e68 0x11 7) for the texts and each player
    /// record's overlay (0x12f548). 0xf0 kept, 0xf1 the task removed.
    pub(crate) fn f_12c568(&mut self, a0: u32, a1: u32) -> u32 {
        let s1 = BM;
        if a1 != 0 {
            return 0;
        }
        match self.ram.ri32(a0) {
            0 => self.ram.w32(a0, self.ram.r32(a0).wrapping_add(1)),
            1 => {}
            0xf0 => {
                self.ram.w32(a0, 0xf0);
                return 0;
            }
            0xf1 => {
                self.f_1254ac(a0);
                return 0;
            }
            _ => return 0,
        }
        if self.ram.r32(0x001f_4270) != 0 {
            self.f_12c6c8();
        }
        let main = self.ram.r8(SYS + 0x1a8);
        if main == 9 || main == 7 {
            return 0;
        }
        self.f_12ca78();
        if self.ram.ri16(s1 + 0xc) == 0 {
            return 0;
        }
        if self.ram.r8(SYS + 0x1aa) != 1 {
            return 0;
        }
        if self.ram.ri16(s1 + 0xe) == 7 {
            return 0;
        }
        self.f_11176c(0, 5);
        self.f_111e68(0x11, 7, 0, 0);
        self.f_11c2d8();
        let mut i = 0i32;
        while i < self.ram.ri16(s1 + 0x38) as i32 {
            let r = s1.wrapping_add((i as u32).wrapping_mul(0x58)).wrapping_add(0x10c);
            self.f_12f548(r, 0);
            i += 1;
        }
        0
    }

    /// 0x12c6c8: the screen fade's frame (0x1f4270 its kind, 0x1f4274 its frame, 0x1f4278 its length): the
    /// screen covered by a black rectangle (0x114eb8, 640 x 448 at the display's offset 0x1f41b8 / 0x1f41ba, the
    /// blend 0x11176c 0 5, no alpha test) whose alpha is by the kind: 1 0x80 x (1 - t) (from black), 2 the same
    /// with the colour 0xffffff, -1 0x80 x t (to black), -2 the same with 0xffffff, -3 0x80 at once (t = frame /
    /// length, 1 once past it). Then the frame counted: kinds 1 / 2 end (0x1f4270 0) once past their length,
    /// -1 / -2 count up to length + 10 and stay. Any other kind draws with the caller's s1 register as the colour
    /// (the switch leaves the register as it was; the only caller, 0x12c568, holds 0x1f5288 there).
    pub(crate) fn f_12c6c8(&mut self) {
        let t = self.ram.ri32(SYS + 0x204);
        let len = self.ram.ri32(SYS + 0x208);
        let f1 = if t < len { ps2_div(t as f32, len as f32) } else { 1.0 };
        let kind = self.ram.ri32(0x001f_4270);
        let colour = match kind {
            -3 => 0x8000_0000u32,
            -2 => (((f1 * 128.0) as i32 as u32) << 24) | 0x00ff_ffff,
            -1 => ((f1 * 128.0) as i32 as u32) << 24,
            1 => (((1.0 - f1) * 128.0) as i32 as u32) << 24,
            2 => ((((1.0 - f1) * 128.0) as i32 as u32) << 24) | 0x00ff_ffff,
            _ => BM,
        };
        self.f_11176c(0, 5);
        self.f_111e68(0, 0, 0, 0);
        let y = self.ram.ri16(SYS + 0x14a) as i64 as u64;
        let x = self.ram.ri16(SYS + 0x148) as i32 as u32 as u64;
        self.f_114eb8(0x00ff_ffff_0000_0000, (y << 32) | x, (0x1c0u64 << 32) | 0x280, colour);
        self.f_11c2d8();
        match self.ram.ri32(SYS + 0x200) {
            1 | 2 => {
                if self.ram.ri32(SYS + 0x208) < self.ram.ri32(SYS + 0x204) {
                    self.ram.w32(SYS + 0x200, 0);
                } else {
                    self.ram.w32(SYS + 0x204, self.ram.r32(SYS + 0x204).wrapping_add(1));
                }
            }
            -2 | -1 => {
                let t = self.ram.ri32(SYS + 0x204);
                if self.ram.ri32(SYS + 0x208).wrapping_add(0xa) >= t {
                    self.ram.w32(SYS + 0x204, t.wrapping_add(1) as u32);
                }
            }
            _ => {}
        }
    }

    /// 0x12c940: the pads of the records playing for at least 11 frames merged (unless the main loop is in state
    /// 9; in flow states 1..3 and 5..7, when any record plays or waits, 0x12be24 1): the four button halfwords
    /// (+0xa, +0xc, +0xe, +0x10) of the pad block 0x1f4d30 cleared, then each such record's pad's (0x1f4c30 + 0x40
    /// x the record's index) or-ed in.
    pub(crate) fn f_12c940(&mut self) {
        if self.ram.r8(SYS + 0x1a8) == 9 {
            return;
        }
        let st = self.ram.ri16(BM + 0xa) as i32 as u32;
        if !matches!(st, 1 | 2 | 3 | 5 | 6 | 7) {
            return;
        }
        if self.f_12be24(1) == 0 {
            return;
        }
        let a1 = 0x001f_4d30u32;
        for o in [0xeu32, 0x10, 0xc, 0xa] {
            self.ram.w16(a1 + o, 0);
        }
        let n = self.ram.ri16(0x001f_52c0) as i32;
        let mut i = 0i32;
        while i < n {
            let r = BM + 0x10c + (i as u32) * 0x58;
            if self.ram.ri16(r + 6) == 2 && self.ram.ri32(r + 0x18) >= 0xb {
                let p = ((i as u32) << 6).wrapping_add(0x001f_4c30);
                for o in [0xau32, 0xc, 0x10, 0xe] {
                    let v = self.ram.r16(a1 + o) | self.ram.r16(p + o);
                    self.ram.w16(a1 + o, v);
                }
            }
            i += 1;
        }
    }

    /// 0x12ca78: the pause by the flow state (0x1f5292): in states 1..3 and 5..7 the pause menu (0x11d0b4 on the
    /// merged pad 0x1f4d30) when the flow word has 0x20, the flow ended (0x12bbf0) when it gives a negative value;
    /// else the pause flag cleared (0x11cf80 0); state 4 the pause flag set (0x11cf80 1).
    pub(crate) fn f_12ca78(&mut self) {
        match self.ram.ri16(BM + 0xa) as i32 as u32 {
            1 | 2 | 3 | 5 | 6 | 7 => {
                if self.ram.r32(BM) & 0x20 != 0 {
                    if (self.f_11d0b4(0x001f_4d30) as i32) < 0 {
                        self.f_12bbf0();
                    }
                } else {
                    self.f_11cf80(0);
                }
            }
            4 => {
                self.f_11cf80(1);
            }
            _ => {}
        }
    }

    /// 0x11cf80: the pause flag (0x1f4058) for the frame: 0 while the pause is off (0x1f405c negative); while its
    /// hold count (0x1f405e) runs 1, counted down (0 on its last frame); else `a0`. Gives the flag (signed).
    pub(crate) fn f_11cf80(&mut self, a0: u32) -> u32 {
        if self.ram.ri16(0x001f_405c) < 0 {
            self.ram.w16(0x001f_4058, 0);
            return 0;
        }
        if self.ram.ri16(0x001f_405e) != 0 {
            let n = self.ram.r16(0x001f_405e).wrapping_sub(1);
            self.ram.w16(0x001f_405e, n);
            self.ram.w16(0x001f_4058, if n != 0 { 1 } else { 0 });
        } else {
            self.ram.w16(0x001f_4058, a0 as u16);
        }
        self.ram.ri16(0x001f_4058) as i32 as u32
    }

    /// 0x12f548: the player record `a0`'s overlay (connected records only, +0 bit 0): 0x12ee8c with kind 1 when
    /// the flow word has bit 0, or (unless the record waits to continue, state 3) only one record waits to
    /// continue (0x12be94), or the flow's input has 0x40 (0x12bd8c), or the stage table is finished (0x12bdbc);
    /// kind 0 else. `a1` passed on.
    pub(crate) fn f_12f548(&mut self, a0: u32, a1: u32) {
        if self.ram.r16(a0) & 1 == 0 {
            return;
        }
        let one = self.ram.r32(BM) & 1 != 0 || (self.ram.ri16(a0 + 6) != 3 && self.f_12be94() == 1) || self.f_12bd8c(a0) != 0 || self.f_12bdbc(a0) != 0;
        self.f_12ee8c(a0, one as u32, a1);
    }

    /// 0x12ee8c: the player record `a0`'s overlay (with a game screen, 0x1f5296 not 0; only screen 4 draws one):
    /// at x 0x18 (pad 0) or 0x178, y 0x1c, blinking by its timer +0x18 (on for 31 of every 60 frames). Its state
    /// (+6) as drawn, with kind `a1` 1: 2 (unless the flow is in state 6) counts as 1 when not exactly one record
    /// plays, 0, 1 and 3 count as 1. On: 0 "PRESS START BUTTON" in game mode 2 (0x12e9d4), 1 "PLEASE WAIT" in
    /// game mode 2 (0x12edf0), 2 the time (0x12ec2c) when one record plays else "CHALLENGER" (0x12ea08), 3
    /// "PRESS START BUTTON" while its countdown runs. Off: 0 "AWAITING CHALLENGER" / "GAME OVER" in game mode 2
    /// (0x12ee24), 1 "PLEASE WAIT" in mode 2, 2 as on, 3 "CONTINUE? n" (0x12ed78) while its countdown runs. `a2`
    /// is not read.
    pub(crate) fn f_12ee8c(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a2;
        let s3 = BM;
        if self.ram.ri16(s3 + 0xe) == 0 {
            return;
        }
        let s2 = if self.ram.ri16(a0 + 4) != 0 { 0x178 } else { 0x18 };
        let s4 = 0x1c;
        let mut s0 = self.ram.ri16(a0 + 6) as i32;
        if a1 != 0 {
            if s0 == 2 {
                if self.ram.ri16(s3 + 0xa) != 6 {
                    if self.f_12be24(0) != 1 {
                        s0 = 1;
                    }
                }
            } else if s0 < 3 {
                if s0 >= 0 {
                    s0 = 1;
                }
            } else if s0 == 3 {
                s0 = 1;
            }
        }
        let t = self.ram.ri32(a0 + 0x18);
        let off = t.wrapping_rem(0x3c) >= 0x1f;
        // the jump tables at 0x1fe420 (on) and 0x1fe440 (off): only screen 4 (index 3) has a case
        let screen = (self.ram.r16(s3 + 0xe).wrapping_sub(1) as i16 as i32 as u32) == 3;
        if !screen {
            return;
        }
        let mode2 = |m: &Self| m.ram.ri16(s3 + 0xc) == 2;
        if !off {
            match s0 {
                1 => {
                    if mode2(self) {
                        self.f_12edf0(a0, s2, s4, 0);
                    }
                }
                2 => {
                    if self.f_12be24(0) == 1 {
                        self.f_12ec2c(a0, s2, s4, 0);
                    } else {
                        self.f_12ea08(a0, s2, s4, 0);
                    }
                }
                0 => {
                    if mode2(self) {
                        self.f_12e9d4(a0, s2, s4, 0);
                    }
                }
                3 => {
                    if self.ram.ri32(a0 + 0x18) >= 0 {
                        self.f_12e9d4(a0, s2, s4, 0);
                    }
                }
                _ => {}
            }
        } else {
            match s0 {
                1 => {
                    if mode2(self) {
                        self.f_12edf0(a0, s2, s4, 0);
                    }
                }
                0 => {
                    if mode2(self) {
                        self.f_12ee24(a0, s2, s4, 0);
                    }
                }
                2 => {
                    if self.f_12be24(0) == 1 {
                        self.f_12ec2c(a0, s2, s4, 0);
                    } else {
                        self.f_12ea08(a0, s2, s4, 0);
                    }
                }
                3 => {
                    if self.ram.ri32(a0 + 0x18) >= 0 {
                        self.f_12ed78(a0, s2, s4, 0);
                    }
                }
                _ => {}
            }
        }
    }

    /// 0x12e9d4: "PRESS START BUTTON" at (`a1`, `a2`) (scale gp-0x7f84, colour 0x8040c0c0).
    pub(crate) fn f_12e9d4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let _ = (a0, a3);
        let s = gp_scale(self, 0x7f84);
        self.f_1ae8e0(0x001f_e2e0, a1, a2, 0x8040_c0c0, 1, s, s);
    }

    /// 0x12ea08: the record `a0`'s challenger line at (`a1`, `a2`) unless it has flag 0x20: without the winner
    /// mark (flag 4) "CHALLENGER" (scale gp-0x7f80); with it, its wins (+0x38, kept at most 999; none: nothing)
    /// as "CHAMPION 1 WIN" / "CHAMPION n WINS" (scale gp-0x7f7c); colour 0x802080ff.
    pub(crate) fn f_12ea08(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let f = self.ram.r16(a0);
        if f & 0x20 != 0 {
            return;
        }
        if f & 4 == 0 {
            let s = gp_scale(self, 0x7f80);
            self.f_1ae8e0(0x001f_e2f8, a1, a2, 0x8020_80ff, 1, s, s);
            return;
        }
        let mut n = self.ram.ri32(a0 + 0x38);
        if n == 0 {
            return;
        }
        if n >= 0x3e8 {
            n = 0x3e7;
            self.ram.w32(a0 + 0x38, n as u32);
        }
        let sp = self.libc_frame_enter(0x130);
        let fmt = if n == 1 { 0x001f_e308 } else { 0x001f_e318 };
        self.f_1ebd30(sp, fmt, [n as u32, a3, 0, 0, 0, 0]);
        let s = gp_scale(self, 0x7f7c);
        self.f_1ae8e0(sp, a1, a2, 0x8020_80ff, 1, s, s);
        self.libc_frame_leave(sp, 0x130);
    }

    /// 0x12ead8: the stage line at (`a1`, `a2`) unless the record `a0` has flag 0x20, by the game mode (colour
    /// 0x8040ff40): 2 "SPECIAL STAGE" when the flow's input has 0x40 (scale gp-0x7f78 x gp-0x7f74), "FINAL STAGE"
    /// on the last stage (0x12bd3c; scale 0.5 x gp-0x7f74), else "STAGE n"; 3 "FIGHT n"; 5 "STAGE n" (n the stage
    /// counter 0x1f52ba + 1; scale gp-0x7f70); modes 0, 1, 4, 6..9 nothing; any other mode the buffer as it is.
    pub(crate) fn f_12ead8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let _ = a3;
        let s0 = (self.ram.ri16(BM + 0x32) as i32).wrapping_add(1) as u32;
        if self.ram.r16(a0) & 0x20 != 0 {
            return;
        }
        let mode = self.ram.ri16(BM + 0xc) as i32 as u32;
        let sp = self.libc_frame_enter(0x140);
        let colour = 0x8040_ff40;
        let plain = |m: &mut Self| {
            let s = gp_scale(m, 0x7f70);
            m.f_1ae8e0(sp, a1, a2, colour, 1, s, s);
        };
        match mode {
            2 => {
                if self.f_12bd8c(0) != 0 {
                    self.f_1ebd30(sp, 0x001f_e330, [a2, 0, 0, 0, 0, 0]);
                    let (sx, sy) = (gp_scale(self, 0x7f78), gp_scale(self, 0x7f74));
                    self.f_1ae8e0(sp, a1, a2, colour, 1, sx, sy);
                } else if self.f_12bd3c() != 0 {
                    self.f_1ebd30(sp, 0x001f_e340, [a2, 0, 0, 0, 0, 0]);
                    let sy = gp_scale(self, 0x7f74);
                    self.f_1ae8e0(sp, a1, a2, colour, 1, 0.5, sy);
                } else {
                    self.f_1ebd30(sp, 0x001f_e350, [s0, 0, 0, 0, 0, 0]);
                    plain(self);
                }
            }
            3 => {
                self.f_1ebd30(sp, 0x001f_e360, [s0, 0, 0, 0, 0, 0]);
                plain(self);
            }
            5 => {
                self.f_1ebd30(sp, 0x001f_e350, [s0, 0, 0, 0, 0, 0]);
                plain(self);
            }
            m if m >= 0xa => plain(self),
            _ => {}
        }
        self.libc_frame_leave(sp, 0x140);
    }

    /// 0x12ec2c: the record `a0`'s time line at (`a1`, `a2`) unless it has flag 0x20 or the flow is in state 6:
    /// the stage line (0x12ead8), then (unless the flow's input has 0x40) its time +0x50 in frames, when not 0, as
    /// seconds and hundredths ("%2d\"%02d") or, past a minute, minutes, seconds, hundredths ("%2d'%02d\"%02d",
    /// at most 99'59"99), scale gp-0x7f6c, colour 0x80ff4040.
    pub(crate) fn f_12ec2c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let _ = a3;
        if self.ram.r16(a0) & 0x20 != 0 {
            return;
        }
        if self.ram.ri16(BM + 0xa) == 6 {
            return;
        }
        self.f_12ead8(a0, a1, a2, 0);
        if self.f_12bd8c(0) != 0 {
            return;
        }
        let n = self.ram.ri32(a0 + 0x50);
        if n == 0 {
            return;
        }
        let secs = n.wrapping_div(0x3c);
        let hundredths = n.wrapping_rem(0x3c).wrapping_mul(100).wrapping_div(0x3c);
        let mut minutes = secs.wrapping_div(0x3c);
        let mut s = secs.wrapping_rem(0x3c);
        let mut h = hundredths;
        let sp = self.libc_frame_enter(0x140);
        if minutes == 0 {
            self.f_1ebd30(sp, 0x001f_e370, [s as u32, h as u32, 0, 0, 0, 0]);
        } else {
            if minutes >= 0x64 {
                h = 0x63;
                minutes = 0x63;
                s = 0x3b;
            }
            self.f_1ebd30(sp, 0x001f_e388, [minutes as u32, s as u32, h as u32, 0, 0, 0]);
        }
        let sc = gp_scale(self, 0x7f6c);
        self.f_1ae8e0(sp, a1, a2, 0x80ff_4040, 1, sc, sc);
        self.libc_frame_leave(sp, 0x140);
    }

    /// 0x12ed78: "CONTINUE? n" at (`a1`, `a2`), n the record `a0`'s countdown +0x18 / 78 (scale gp-0x7f68,
    /// colour 0x802080ff).
    pub(crate) fn f_12ed78(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let _ = a3;
        let n = self.ram.ri32(a0 + 0x18).wrapping_div(0x4e);
        let sp = self.libc_frame_enter(0x130);
        self.f_1ebd30(sp, 0x001f_e3a0, [n as u32, 0, 0, 0, 0, 0]);
        let s = gp_scale(self, 0x7f68);
        self.f_1ae8e0(sp, a1, a2, 0x8020_80ff, 1, s, s);
        self.libc_frame_leave(sp, 0x130);
    }

    /// 0x12edf0: "PLEASE WAIT" at (`a1`, `a2`) (scale gp-0x7f64, colour 0x802080ff).
    pub(crate) fn f_12edf0(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let _ = (a0, a3);
        let s = gp_scale(self, 0x7f64);
        self.f_1ae8e0(0x001f_e3b0, a1, a2, 0x8020_80ff, 1, s, s);
    }

    /// 0x12ee24: "GAME OVER" (the record `a0` has flag 0x10; scale gp-0x7f60, colour 0x804040ff) or "AWAITING
    /// CHALLENGER" (scale gp-0x7f5c, colour 0x802080ff) at (`a1`, `a2`).
    pub(crate) fn f_12ee24(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let _ = a3;
        if self.ram.r16(a0) & 0x10 != 0 {
            let s = gp_scale(self, 0x7f60);
            self.f_1ae8e0(0x001f_e3c0, a1, a2, 0x8040_40ff, 1, s, s);
        } else {
            let s = gp_scale(self, 0x7f5c);
            self.f_1ae8e0(0x001f_e3d0, a1, a2, 0x8020_80ff, 1, s, s);
        }
    }

    /// 0x1bb208: the options `a0` applied (the boot's, after the system tasks): the match settings (0x12aa48; its
    /// pass-through register given 0), the vibration (+0x46, 0x11f4ac), the music and sound volumes (+0xc
    /// 0x1c4754, +0xa 0x1c47bc) and the output mode (+6, 0x1c4808).
    pub(crate) fn f_1bb208(&mut self, a0: u32) {
        self.f_12aa48(a0, 0);
        self.f_11f4ac(self.ram.ri16(a0 + 0x46) as i32 as u32);
        self.f_1c4754(self.ram.ri16(a0 + 0xc) as i32 as u32);
        self.f_1c47bc(self.ram.ri16(a0 + 0xa) as i32 as u32);
        self.f_1c4808(self.ram.ri16(a0 + 6) as i32 as u32);
    }

    /// 0x119b48: the file layer set up with the device `a0` (the boot passes 1, the disc): the file cache emptied
    /// (0x11a760 with no entries: the word 0x20df10 and the cache record 0x20e4e0's counts, table and sizes 0),
    /// then the mode (0x119b7c: the half word 0x20df0c; the device's own start, 0x11b4cc for the disc or
    /// 0x11fac8's message, has no effect in the engine, which reads the game's files itself).
    pub(crate) fn f_119b48(&mut self, a0: u32) {
        self.ram.w32(0x0020_df10, 0);
        let c = 0x0020_e4e0u32;
        self.ram.w16(c, 0);
        self.ram.w16(c + 2, 0);
        for o in [8u32, 0xc, 0x10, 0x14] {
            self.ram.w32(c + o, 0);
        }
        self.ram.w16(0x0020_df0c, a0 as u16);
    }

    /// 0x120950: the maths library's set up: the unit matrix at 0x1f41c0 (the shapes' and packets' "no matrix"), then
    /// three tables from the pool: the sines (gp - 0x7a1c, 0x4000 floats over a turn: sinf(i x 360 / 16384 x deg)),
    /// the arc cosines (gp - 0x7a18, 0x4000 halfwords: acosf(2i / 16384 - 1) x 10430.378 truncated, then 0x5b at the
    /// last and 0 after it) and the arc tangents (gp - 0x7a14, 0x800 halfwords: atanf(i / 2048) x 10430.378, then
    /// 0x2000), each float step in the program's order. Its VU0 microcode's upload (VIF0's DMA) has no effect in the
    /// engine.
    pub(crate) fn f_120950(&mut self) {
        for r in 0..4u32 {
            for c in 0..4u32 {
                self.ram.wf32(0x001f_41c0 + 0x10 * r + 4 * c, if r == c { 1.0 } else { 0.0 });
            }
        }
        let pool = 0x001f_4e78;
        let sines = self.f_123544(pool, 0x1_0000);
        self.ram.w32(GP - 0x7a1c, sines);
        let acos = self.f_123544(pool, 0x8002);
        self.ram.w32(GP - 0x7a18, acos);
        let atan = self.f_123544(pool, 0x1002);
        self.ram.w32(GP - 0x7a14, atan);
        let (turn, step, deg) = (360.0f32, f32::from_bits(0x3880_0000), self.ram.rf32(GP - 0x7fcc));
        for i in 0..0x4000u32 {
            let x = (i as i32 as f32) * turn * step * deg;
            let v = self.f_1e57d8(x);
            self.ram.wf32(self.ram.r32(GP - 0x7a1c) + 4 * i, v);
        }
        let scale = self.ram.rf32(GP - 0x7fc8);
        for i in 0..0x4000u32 {
            let x = ((2 * i) as i32 as f32) * step - 1.0;
            let v = self.f_1e58c8(x) * scale;
            self.ram.w16(self.ram.r32(GP - 0x7a18) + 2 * i, v as i32 as u16);
        }
        let t = self.ram.r32(GP - 0x7a18);
        self.ram.w16(t + 0x7ffe, 0x5b);
        self.ram.w16(t + 0x8000, 0);
        let (step, scale) = (f32::from_bits(0x3a00_0000), self.ram.rf32(GP - 0x7fc4));
        for i in 0..0x800u32 {
            let v = self.f_1e5428((i as i32 as f32) * step) * scale;
            self.ram.w16(self.ram.r32(GP - 0x7a14) + 2 * i, v as i32 as u16);
        }
        let t = self.ram.r32(GP - 0x7a14);
        self.ram.w16(t + 0x1000, 0x2000);
    }

    /// 0x12b7a8: the screen kind 0x1f5296 set to 7 (the main loop's opening movie state).
    pub(crate) fn f_12b7a8(&mut self) {
        self.ram.w16(0x001f_5296, 7);
    }

    /// 0x12d124: the records (rankings, play data: 0x1f5578, 0x710 bytes) cleared, at boot.
    pub(crate) fn f_12d124(&mut self) {
        self.f_1ebac8(0x001f_5578, 0, 0x710);
    }

    /// 0x12d194: the records' changed word (0x1f5598: a save is due).
    pub(crate) fn f_12d194(&mut self) -> u32 {
        self.ram.r32(0x001f_5598)
    }

    /// 0x16d768: the 3D defaults at boot: the camera record `a0` (+0x20 (0, -100, -450, 1) its place, +0x30 (0,
    /// -100, 0, 1) its target, +0x10 (0, 0, 1, 1), +0 (0, 1, 0, 1) its up, +0x40.. 0), the three lights'
    /// directions (0x121170: 0x1f4650 angles -0x6000 / -0x2000, 0x1f4660 -0x1555 / 0x2000, 0x1f4670 0xc000 /
    /// 0x2aaa), their colours 0x1f46a0.. (0.6, 0.2, 0.1 grey, w 1) and the ambient rows 0x1f46d0.. (0.2, w 0), the
    /// colour state (0x11e4c4: 0x10, 0x10, 0x20, alpha kept, q -1), the fog 0x1f4820 (0x113b3c, near 9000, far
    /// 10000) and its colour (0x113e10: 0x10, 0x10, 0x20).
    pub(crate) fn f_16d768(&mut self, a0: u32) {
        let one = 1.0f32;
        let (m100, m450) = (-100.0f32, -450.0f32);
        for (o, v) in
            [(0x20, [0.0, m100, m450, one]), (0x30, [0.0, m100, 0.0, one]), (0x10, [0.0, 0.0, one, one]), (0x00, [0.0, one, 0.0, one]), (0x40, [0.0; 4])]
        {
            self.ram.wv4(a0 + o, v);
        }
        self.f_121170(0x001f_4650, (-0x6000i32) as u32, (-0x2000i32) as u32, 0.0);
        self.f_121170(0x001f_4660, (-0x1555i32) as u32, 0x2000, 0.0);
        self.f_121170(0x001f_4670, 0xc000, 0x2aaa, 0.0);
        let s = 0x001f_4650u32;
        let (c0, c1, c2) = (self.ram.rf32(0x0020_c104), self.ram.rf32(0x0020_c108), self.ram.rf32(0x0020_c10c));
        self.ram.wv4(s + 0x50, [c0, c0, c0, one]);
        self.ram.wv4(s + 0x60, [c1, c1, c1, one]);
        self.ram.wv4(s + 0x70, [c2, c2, c2, one]);
        for o in [0x80, 0x90, 0xa0] {
            self.ram.wv4(s + o, [c1, c1, c1, 0.0]);
        }
        self.f_11e4c4(0x10, 0x10, 0x20, u32::MAX, -1.0);
        let (near, far) = (self.ram.rf32(0x0020_c110), self.ram.rf32(0x0020_c114));
        self.f_113b3c(0x001f_4820, near, far);
        self.f_113e10(0x001f_4820, 0x10, 0x10, 0x20);
    }

    /// 0x1c0d0c: the words 0x1f4b9c, 0x1f4b9e 1, 0x1f4ba0 / 0x1f4ba2 0, 0x1f4ba4 1 (the boot's settings).
    pub(crate) fn f_1c0d0c(&mut self) {
        self.ram.w16(0x001f_4b9c, 1);
        self.ram.w16(0x001f_4b9e, 1);
        self.ram.w16(0x001f_4ba0, 0);
        self.ram.w16(0x001f_4ba2, 0);
        self.ram.w16(0x001f_4ba4, 1);
    }

    /// 0x1c131c: the settings 0x1f4b84..0x1f4bae at boot (a0 0x1f4b88, a1 0x1f4b8c, a2 0x1f4b94; the others fixed).
    pub(crate) fn f_1c131c(&mut self, a0: u32, a1: u32, a2: u32) {
        for (a, v) in [
            (0x4b8c, a1 as u16),
            (0x4b8e, 0),
            (0x4b90, 100),
            (0x4b92, 0),
            (0x4b84, 1),
            (0x4b94, a2 as u16),
            (0x4b96, 1),
            (0x4b98, 100),
            (0x4b9a, 0),
            (0x4b86, 0),
            (0x4b88, a0 as u16),
            (0x4b8a, 0x80),
            (0x4ba6, 0xd),
            (0x4ba8, 10),
            (0x4baa, 0xc),
            (0x4bac, 8),
            (0x4bae, 10),
        ] {
            self.ram.w16(0x001f_0000 + a, v);
        }
    }
}
