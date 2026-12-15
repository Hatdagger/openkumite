//! The move script interpreter (SLUS_200.71 0x28FD38): per player it runs the current move's script (bin [21], the
//! common ones for moves >= 0x2000) from the script pointer [64F150 + 4p] until a wait (op 1), a stop (7, 0xF), the
//! end (-1) or an op it does not know; the ops set the motion clock 0x530CE0 + 0x34p, the hit parts, turns, sounds
//! and the move's flags in the gp block 0x64F0F8..0x64F3F8. Read op by op from the executable (doa2core RE.md "The
//! script interpreter 0x28FD38"); `fNNN` fields are [64FNNN + p] (u8), [64FNNN + 2p] (u16) or [64FNNN + 4p] (u32 / f32),
//! `bNN` the player struct's (commands::Side).

use super::chooser::{Common, Fighter};
use super::commands::{Fight, Side};
use crate::dead_or_alive::doa2;

/// Where a script pointer points: the script of move `id` (& 0x3FF) in player `bin`'s bin (2: the common scripts of
/// bin/anime_cm.bin), word `word`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct At {
    pub bin: u8,
    pub id: u16,
    pub word: u16,
}

/// A player's script state: the pointer, its gp block fields, the motion clock 0x530CE0 + 0x34p (`mNN`), the hit
/// parts (0x48C250 + 0x1E p, 0x48C290 + 0x20 p, 0x48B5E0 + 8p: (byte, byte) per slot) and the sound queue 0x531870 +
/// 0x28p (`sNN`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Script {
    pub at: At,
    pub f0f8: u16,
    pub f100: u8,
    /// [64F110 + p] (the script start's: the move is a reaction / thrown one)
    pub f110: u8,
    pub f108: u8,
    pub f128: u8,
    /// u16 [64F130 + 2p] (+0x3A as an s16 when [64F138] turns 2 -> 3)
    pub f130: u16,
    pub f138: u8,
    pub f160: u8,
    pub f168: u16,
    pub f170: u16,
    pub f178: u8,
    pub f188: f32,
    pub f190: f32,
    pub f1a0: u16,
    pub f1c8: u8,
    pub f1d0: f32,
    pub f1d8: u8,
    pub f1f0: u16,
    pub f200: u16,
    /// [64F208 + 2p] the frame the script waits for (-1: none), [64F210 + 2p] the motion's frames
    pub f208: i16,
    pub f210: i16,
    pub f218: u16,
    pub f220: u8,
    pub f230: u16,
    pub f240: u8,
    pub f250: u8,
    pub f258: u8,
    pub f260: u16,
    pub f268: u8,
    pub f270: u8,
    pub f278: u8,
    pub f280: u8,
    pub f290: i32,
    pub f298: i32,
    pub f2a0: f32,
    pub f2a8: u16,
    pub f2b0: u8,
    pub f2b8: u8,
    pub f2c0: u8,
    pub f2c8: f32,
    pub f2d0: f32,
    pub f2d8: u8,
    pub f2f0: u8,
    pub f2f8: u8,
    /// bytes [64F300 + 2p], [64F301 + 2p] (0x28FB08)
    pub f300: [u8; 2],
    /// [64F310 + 2p] the voice asked for
    pub f310: u16,
    /// the wait step's (0x2933C0): [64F318 + p] how [64F1F0 + 2p] (the frame the waits run to) is counted (0 none),
    /// f32 [64F320 + 4p], u16 [64F328 / 330 / 338 + 2p]
    pub f318: u8,
    pub f320: f32,
    pub f328: u16,
    pub f330: u16,
    pub f338: u16,
    pub f340: u16,
    pub f350: u16,
    pub f358: u8,
    pub f360: u16,
    pub f368: u8,
    pub f370: u8,
    pub f380: u16,
    pub f388: i16,
    pub f390: u8,
    pub f398: u8,
    pub f3a0: u8,
    pub f3a8: u8,
    /// s8 [64F3E0 + 4p] .. [64F3E2 + 4p]
    pub f3e0: [i8; 3],
    /// the if-flags [64F3E8 + 2p], [64F3E9 + 2p] (ops 0x68xx) and [64F3F0 + 2p], [64F3F1 + 2p] (0x69xx): [0] set skips the
    /// gated ops
    pub f3e8: [u8; 2],
    pub f3f0: [u8; 2],
    /// the motion clock: f32 +0 / +4 / +0x24, s32 +0xC, s16 +0x22; s32 +0x14 the frame, +0x18 the frame the script
    /// waits for, +0x1C the one it ran to; +0x2C 1 when op 0 / 4 / 5 / 0x21 set the frame; +0x30 1: the script ended
    pub m0: f32,
    pub m4: f32,
    pub mc: i32,
    pub m22: i16,
    pub m24: f32,
    pub m14: i32,
    pub m18: i32,
    pub m1c: i32,
    pub m2c: u32,
    pub m30: u32,
    pub hp19: [[u8; 2]; 15],
    pub hp20: [[u8; 2]; 16],
    pub hp34: [[u8; 2]; 4],
    /// the sounds asked for this frame (0x29CA40: at most 4) and the record's +0x1C (op 0x49's effect, 0x29CAA0),
    /// +0x20 / +0x22 / +0x24
    pub sn: u32,
    pub sounds: [u32; 4],
    pub s1c: u16,
    pub s20: u16,
    pub s22: u16,
    pub s24: u8,
    /// [64E440 + 2p] (1 or -1: which way the ops 0xD / 0x27 / 0x28 / 0x32 turn), [64E590 + 2p] (non-zero: the sounds
    /// >= 0x1000 are off), [64E438 + p], [64FCB0 + p], [64FB10 + p], [650818 + p] (non-zero: the sounds < 0x1000 are off)
    pub e440: i16,
    pub e590: u16,
    pub e438: u8,
    pub fcb0: u8,
    pub fb10: u8,
    pub x0818: u8,
    /// 0x52FE20 + 0x1C p +0x18 / +0x1A (op 0x57)
    pub x2fe38: u8,
    pub x2fe3a: u8,
    /// the motion set's (crate::dead_or_alive::doa2::motion): [64F0D8 + p] (1 once 0x294258 ran since the set), [64F140 + p] / [64F148 + 2p]
    /// (Kasumi's move 0x101 turned around: the foe's +0x18), [64F228 + p] [64F220]'s before, f32 [64F238 + 4p] (the
    /// guard turn's fraction of a step),
    /// [64F288 + p], [64F2E0 + 2p] / [64F2E8 + p] the action / state when 0x294258 last ran, s8 [64F308 + p],
    /// [64F378 + p], [64F3B0 + 2p] [64E440]'s and [64F3B8 + 2p] [64F1F0]'s before the set, [64F3C0 + 2p] [64F1A0]'s
    /// last frame; the motion clock's f32 +8, s32 +0x10 (the motion's first frame), s16 +0x20; the sound queue's +4
    pub f0d8: u8,
    pub f140: u8,
    pub f148: u16,
    pub f228: u8,
    pub f238: f32,
    pub f288: u8,
    pub f2e0: u16,
    pub f2e8: u8,
    pub f308: i8,
    pub f378: u8,
    pub f3b0: i16,
    pub f3b8: u16,
    pub f3c0: u16,
    /// f32 [64F3D0 + 4p] the motion's time in steps (crate::dead_or_alive::doa2::motion::steps)
    pub f3d0: f32,
    pub m8: f32,
    pub m10: i32,
    pub m20: i16,
    pub s4: u32,
    /// the motion playback's (crate::dead_or_alive::doa2::motion): [64F120 + 2p] (0x7777: the motion is over), [64F1F8 + 2p] the motion,
    /// f32 [64F1E0 + 4p] / [64F1E8 + 2p] its time and frame, [64F248 + 2p], f32 [64F3C8 + 4p] the slow frames' count
    pub f120: u16,
    pub f1f8: u16,
    pub f1e0: f32,
    pub f1e8: u16,
    pub f248: u16,
    pub f3c8: f32,
    /// [64F1A8 + 4p] the player's +0x14 (yaw) when the motion task last ended free, [64F1C0 + 2p] its +0x14 at the
    /// frame's end (0x29A948)
    pub f1a8: u32,
    pub f1c0: u16,
}

/// The 0x52FE60 records op 0x39 clears (two of 0x20 bytes: u32 +0 / +4 / +8, u16 +0x10, byte +0x12).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trail {
    pub w: [u32; 3],
    pub h10: u16,
    pub b12: u8,
}

/// (int)((double)v * 65536.0 / 360.0): degrees to the game's angle units (libgcc soft doubles, constants 0x633348..).
fn fix(v: i16) -> i32 {
    (f64::from(v) * 65536.0 / 360.0) as i32
}

/// 0x28FD38: runs player `p`'s script from its pointer (fighter tables `d` by bin, = side in a 1v1).
pub fn run(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let foe = p ^ 1;
    f.sides[p].sc.f208 = -1;
    f.sides[p].sc.f2d8 = 0;
    loop {
        let at = f.sides[p].sc.at;
        let [op, w1, w2] = [0, 1, 2].map(|k| word(d, c, at, k));
        // 0x28FA18: this player's health is not below the foe's
        let me_first = f.sides[p].health >= f.sides[foe].health;
        let (lang, f314, o) = (f.lang, f.f314, f.sides[foe].sc);
        let s = &mut f.sides[p];
        let gated = |s: &Side| s.sc.f3e8[0] != 0 || s.sc.f3f0[0] != 0;
        if op == -1 {
            s.sc.m30 = 1;
            return;
        }
        // the motion headers 0x1E / 0x7777 (the move start 0x28E800 reads them) and unknown ops: the switch's default
        let Some(n) = len(op as u16) else { return };
        if op == 1 {
            s.sc.f3e8 = [0, 0];
            if f314 == 1 {
                return;
            }
        }
        s.sc.at.word = s.sc.at.word.wrapping_add(n);
        let mut ask = None;
        match op as u16 {
            0x6666 => {}
            0 => {
                (s.sc.f200, s.sc.f210) = (w1 as u16, w2);
                (s.sc.m1c, s.sc.m14, s.sc.m2c) = (w2.into(), w2.into(), 1);
            }
            1 => {
                if s.sc.f3f0[0] == 0 {
                    (s.sc.f208, s.sc.m18) = (w1, w1.into());
                    return;
                }
            }
            2 => {
                s.sc.f1d0 = f32::from(w1) / 10.0;
            }
            3 => {
                sound(s, w1 as i32 as u32);
            }
            4 => {
                s.sc.f280 = 1;
                hit_parts(&mut s.sc.hp19, d[p].hit_parts.get(1));
                (s.sc.m14, s.sc.m2c) = (s.sc.m1c, 1);
            }
            5 => {
                (s.sc.m14, s.sc.m2c, s.b39, s.sc.f280) = (s.sc.m1c, 1, 2, 0);
            }
            6 => s.b63 = 1,
            7 => {
                s.sc.f218 = 1;
                return;
            }
            8 => {
                if f314 == 0 && s.sc.f3f0[0] == 0 {
                    s.sc.f1a0 = w1 as u16;
                }
            }
            9 => s.b3b = 2,
            0xA => {
                s.b3a ^= 1;
                let e1 = s.sc.f3e0[1];
                if e1 != -1 && s.sc.f3e0[0] != e1 {
                    s.sc.f3e0[2] = 1;
                }
            }
            0xB => s.sc.f2f0 = 1,
            0xC => s.b36 = w1 as u8,
            0xD => {
                let v = if s.sc.e440 == 1 { fix(w1) } else { fix(w1).wrapping_neg() };
                (s.b18, s.b1c) = (s.b18.wrapping_add(v as u32), s.b1c.wrapping_add(v as u32));
            }
            0xE => {
                s.sc.f240 = s.sc.f240.wrapping_add(1);
                s.b56 = s.sc.f240;
            }
            0xF => {
                if s.sc.f3f0[0] == 0 {
                    s.sc.f390 = 1;
                }
                return;
            }
            0x10 => s.sc.f250 = u8::from(s.sc.f250 == 0),
            0x11 | 0x24 => s.b42 = w1 as u8,
            0x12 => s.sc.f258 = w1 as u8,
            0x13 => {
                // with +0x53 set: the main camera's shake 1 (0x21DF90 / 0x21E610)
                if s.b53 != 0 {
                    f.cam.shake(1);
                }
                s.sc.s24 = 1;
            }
            0x14 => {
                if s.sc.f0f8 == 0 && !gated(s) {
                    s.sc.f310 = w1 as u16;
                    s.voice(w1 as u16);
                }
            }
            0x15 => {
                if s.sc.f3f0[0] == 0 {
                    s.sc.f260 = w1 as u16;
                }
            }
            0x16 => s.sc.f388 = -2,
            0x17 => s.b63 = 2,
            0x18 => {
                (s.b14, s.sc.f1c8) = (s.b14.wrapping_add(0x8000), 1);
            }
            0x19 => s.sc.f268 = 1,
            0x1A => s.sc.f270 = 1,
            0x1B => (s.sc.f270, s.b49) = (0, 0),
            0x1C => s.b4a = 1,
            0x1D => s.b4a = 0,
            0x1F => s.b4b = w1 as u8,
            0x20 => {
                s.e310 = u8::from(w1 == 0);
                hit_parts(&mut s.sc.hp20, c.script.hit_parts_20.get(w1 as u16 as usize));
            }
            0x21 => {
                s.sc.f280 = 1;
                hit_parts(&mut s.sc.hp19, d[p].hit_parts.get(w1 as u16 as usize));
                (s.sc.m14, s.sc.m2c) = (s.sc.m1c, 1);
            }
            0x22 => s.sc.f290 = w1.into(),
            0x23 => {
                // the low half of the foe's s32, as an s16
                let v = if [3, 4, 8, 9].contains(&s.b45) && s.state != 0xF { o.f298 } else { o.f290 } as i16;
                sound(s, v as i32 as u32);
            }
            0x26 => s.sc.f358 = w1 as u8,
            0x25 => s.sc.f350 = w1 as u16,
            0x27 | 0x28 => {
                let v = if s.sc.e440 == 1 { fix(w1) } else { fix(w1).wrapping_neg() } as u32;
                let at = if op == 0x27 { &mut s.b18 } else { &mut s.b1c };
                *at = at.wrapping_add(v);
            }
            0x29 => s.sc.f2a8 = w1 as u16,
            0x2A => s.sc.f2b0 = 1,
            0x2B => (s.sc.f2b0, s.b55) = (0, 0),
            0x2C => s.sc.f2b8 = 1,
            0x2D => s.sc.f298 = w1.into(),
            0x2E => ask = voice_pick(s, w1, w2).map(|k| (k, w2, -1)),
            0x2F => s.sc.f390 = 2,
            0x30 if s.sc.f3f0[0] == 0 => stop(s),
            0x31 => {
                if !gated(s) {
                    s.sc.f0f8 = w1 as u16;
                }
            }
            0x32 | 0x7781 => {
                let add = if op == 0x32 { s.sc.e440 == 1 } else { s.b3a != 1 };
                let v = if add { fix(w1) } else { fix(w1).wrapping_neg() };
                s.b14 = s.b14.wrapping_add(v as u32);
            }
            0x33 => s.sc.e440 = if s.sc.e440 == 1 { -1 } else { 1 },
            0x34 => {
                hit_parts(&mut s.sc.hp34, c.script.hit_parts_34.get(w1 as u16 as usize));
                s.sc.f3a8 = 1;
            }
            0x35 => {
                // with +0x53 set: the main camera's shake `w1` (0x290EFC)
                if s.b53 != 0 {
                    f.cam.shake(w1.into());
                }
                s.sc.s24 = w1 as u8;
            }
            0x36 => (s.sc.f1a0, s.sc.f160) = (w1 as u16, 1),
            0x37 => {
                if s.sc.f3f0[0] == 0 {
                    (s.sc.f1d0, s.sc.f1d8) = if w1 == 10 { (1.0, 0) } else { (f32::from(w1) / 10.0, 1) };
                }
            }
            0x38 => s.sc.f398 = w1 as u8,
            0x39 => {
                (s.sc.f138, s.b3b) = (2, 2);
                if s.state == 6 || s.state == 4 {
                    f.trails = [Trail { b12: 2, ..Trail::default() }; 2];
                }
            }
            0x3A => (s.sc.f138, s.b3b) = (0, 0),
            0x3B => s.sc.f340 = w1 as u16,
            0x3C => s.sc.f2a0 = f32::from(w1) / 10.0,
            0x3D => s.sc.f2a0 = f32::from(w1) / -10.0,
            0x3E => {}
            0x3F => {
                if let Some(&id) = c.script.sounds_3f.get(usize::from(s.chr)).and_then(|v| v.get(w1 as u16 as usize)) {
                    sound(s, id);
                }
            }
            0x40 => {
                if s.sc.f3f0[0] == 0 {
                    (s.sc.f390, s.b3b) = (3, 1);
                }
            }
            0x41 => {}
            0x42 | 0x5E => {
                if s.sc.f0f8 == 0 && w1 >= 0 && !gated(s) && (op == 0x42 || me_first) {
                    s.sc.f310 = c.script.voices.get(w1 as usize).map_or(0, |&v| v as u16);
                    s.voice(s.sc.f310);
                }
            }
            0x43 => s.sc.f2f0 ^= 1,
            0x44 => s.sc.f2f8 ^= 1,
            0x45 => (s.sc.f360, s.sc.f370, s.sc.f380) = (w1 as u16, 1, w2 as u16),
            0x46 => s.sc.f388 = w1,
            0x47 => (s.sc.f368, s.sc.f370) = (w1 as u8, w1 as u8),
            0x48 => {
                (s.sc.f240, s.action, s.sc.e438, s.b56, s.b39) = (0, s.action.wrapping_add(1), 0, 0, 0);
            }
            0x49 => f.sides[p].sc.s1c = doa2::face::start(f, p, w1) as u16,
            0x4A | 0x4B => {
                if w1 <= 0 {
                    (s.sc.f2c8, s.sc.f2d0) = (if op == 0x4A { 1.0 } else { 0.0 }, 0.0);
                } else {
                    if s.sc.f2c0 == 0 {
                        s.sc.f2c8 = if op == 0x4A { 0.0 } else { 1.0 };
                    }
                    let to = if op == 0x4A { 1.0 } else { 0.0 };
                    s.sc.f2d0 = (to - s.sc.f2c8) / f32::from(w1);
                }
                s.sc.f2c0 = 1;
            }
            0x4C => ask = voice_pick(s, w1, w2).map(|k| (k, w2, i32::from(word(d, c, at, 3)))),
            0x4D => {
                if c.script.flags_4d.get(usize::from(s.chr)).is_some_and(|b| b & 1 != 0) {
                    s.sc.f168 = w1 as u16;
                    let left = w2.wrapping_sub((s.sc.m14 as u16).wrapping_sub(s.sc.m1c as u16) as i16);
                    (s.sc.f188, s.sc.f190) = if left > 0 { (0.0, f32::from_bits(0x3F80_0347) / f32::from(left + 1)) } else { (1.0, 0.0) };
                    s.sc.f178 = 2;
                }
            }
            0x4E => s.sc.f100 = 1,
            0x4F => s.sc.f108 = 1,
            0x50 => s.sc.f128 = 1,
            0x51 | 0x52 => {
                // 0x28F070 / 0x28EFF0: the character's list, w1 1..5 (else the first)
                let list = if op == 0x51 { &c.script.sounds_51 } else { &c.script.sounds_52 };
                let i = w1.wrapping_sub(1) as u16;
                let i = if i < 5 { usize::from(i) } else { 0 };
                if let Some(&id) = list.get(usize::from(s.chr)).and_then(|v| v.get(i)).filter(|&&id| id != 0xFFFE) {
                    sound(s, u32::from(id));
                }
            }
            0x53 => op_53(f, p, w1 as u16, w2 as u16),
            0x54 => s.b34 = 1,
            0x55 => {
                if !gated(s) && (s.sc.e590 == 0 || w1 == 0) {
                    s.sc.e590 = w1 as u16;
                }
            }
            0x56 => {
                if me_first {
                    sound(s, w1 as i32 as u32);
                }
            }
            0x57 => {
                if w1 == 0 {
                    s.sc.x2fe3a = 0;
                } else if s.sc.fcb0 == 0 {
                    (s.sc.x2fe38, s.sc.x2fe3a) = (w1 as u8, 1);
                }
            }
            0x58 => {
                let i = w1 as u16 as usize + if lang == 0 { 0 } else { 3 };
                if let Some(&id) = c.script.sounds_58.get(usize::from(s.chr)).and_then(|v| v.get(i)) {
                    sound(s, id);
                }
            }
            0x59 => s.sc.f360 = w1 as u16,
            0x5A => {
                // 0x296A00: the look's program w1 (bin [23]) for this move
                let lk = &mut s.sk.look;
                (lk.on, lk.pc, lk.time, lk.dur) = (false, None, 0.0, 0.0);
                if w1 > 0 {
                    lk.h4c = s.b2c;
                    if !d[p].look_programs.is_empty() {
                        lk.on = true;
                        lk.pc = d[p].look_programs.get(w1 as usize - 1).copied().flatten();
                    }
                }
            }
            0x5B => s.sc.f3a0 = w1 as u8,
            0x5C => s.sc.f278 = 1,
            0x5D => (s.sc.f278, s.b65) = (0, 0),
            0x6800 | 0x6801 | 0x6900 | 0x6901 => {
                // 0x28FA50 / 0x28FAB0
                let yes = match (op >> 8, w1) {
                    (0x68, 1) => me_first,
                    (0x68, 2) => o.fb10 == 1,
                    (0x69, 1) => lang != 0,
                    (0x69, 0) => lang == 0,
                    _ => false,
                } == (op & 1 == 1);
                let q = if op >> 8 == 0x68 { &mut s.sc.f3e8 } else { &mut s.sc.f3f0 };
                if yes {
                    q[0] = 1;
                } else {
                    *q = [0, 1];
                }
            }
            0x6802 => s.sc.f3e8 = [0, 0],
            0x6803 => s.sc.f3e8 = [s.sc.f3e8[1], 0],
            0x6902 => s.sc.f3f0 = [0, 0],
            0x6903 => s.sc.f3f0 = [s.sc.f3f0[1], 0],
            0x7782 => {}
            _ => {}
        }
        if let Some((k, v, frames)) = ask {
            doa2::face::hand_ask(f, p, k, v, frames);
        }
    }
}

/// 0x28E168 (the motion task's, each frame unless a slow wait holds it): the script runs on while its waits are
/// before the motion's frame; when an op set the frame the clock follows it; then the slow-motion counts by
/// [64F35A] / [64F35B] / +0x60 and [64F110 + p] by the move's kind.
pub fn start(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    f.sides[p].sc.f3e0[..2].copy_from_slice(&[0, -1]);
    let m = f.sides[p].sc;
    if m.m14 >= m.m18 {
        f.sides[p].sc.m2c = 0;
        if m.m30 == 0 && m.m14 >= m.m1c {
            loop {
                run(f, d, c, p);
                let s = &mut f.sides[p];
                if s.b3b == 2 {
                    s.sc.f3e0[1] = s.sc.f3e0[0];
                }
                s.sc.f3e0[0] = s.sc.f3e0[0].wrapping_add(1);
                s.sc.m1c = s.sc.m18;
                if s.sc.m30 != 0 || s.sc.m14 < s.sc.m18 {
                    break;
                }
            }
        }
        let m = &mut f.sides[p].sc;
        if m.m2c != 0 {
            let at = m.m14.wrapping_sub(m.m22.into());
            let (now, was) = (at as f32, m.m4);
            (m.mc, m.m24, m.m4) = (at, now, now);
            m.m0 -= was - now;
        }
    }
    let (f35a, f35b) = (f.f35a, f.f35b);
    let s = &mut f.sides[p];
    if f35a != 0 {
        if s.sc.f358 == 1 && s.b34 != s.sc.f250 {
            s.sc.f1a0 = 5;
            s.sc.f210 = s.sc.f210.wrapping_add(2);
            s.sc.f328 = s.sc.f210 as u16;
        } else if s.sc.f358 == 0 {
            (s.sc.f328, s.sc.f210) = (s.sc.f338, s.sc.f338 as i16);
            (s.sc.f1a0, s.sc.f318, s.sc.f160) = (0, 0, 0);
        }
    }
    let c = &mut s.sc;
    if s.b60 == 1 {
        let n = c.f210;
        let v = (c.f1d0 * 3.0 + f32::from(n) - 1.0) as i32 as i16;
        (c.f340, c.f1a0, c.f330, c.f328) = (3, 4, 4, n as u16);
        c.f210 = if v == 0 { 1 } else { v };
        (c.f320, c.f160, c.f318) = (c.f1d0, 1, 1);
    }
    if f35b != 0 {
        c.f130 = 1;
        c.f1a0 = if c.f340 == 0 { 0 } else { c.f340.wrapping_add(1) };
        let n = c.f210;
        (c.f330, c.f328) = (c.f1a0, n as u16);
        if c.f350 != 0 {
            (c.f210, c.f328) = (c.f350 as i16, 1);
        } else {
            c.f210 = ((f32::from(c.f340 as i16) * c.f1d0) as i32 + i32::from(n) - 1) as i16;
        }
        if c.f210 == 0 {
            c.f210 = 1;
        }
        if c.f1a0 != 0 {
            c.f320 = if c.f350 != 0 { f32::from(c.f210) / f32::from(c.f340 as i16) } else { c.f1d0 };
            (c.f160, c.f318) = (1, 1);
        }
    }
    c.f110 = u8::from(s.b32 == 1 || [0xC, 0xF, 9].contains(&s.state) || (s.state == 8 && c.f258 != 0) || (s.state == 3 && (0xA4..=0xA5).contains(&s.action)) || (s.state == 0xD && s.action == 0xD1));
}

/// 0x28FBB8 (the motion task's after a motion change): runs the script's ops up to the motion's frame [64F210 + 2p]
/// at once ([64F314] = 1: ops 1 and 8 do not wait), skipping the waits before it.
pub fn catch_up(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let s = f.sides[p].sc;
    if s.f210 >= s.f208 && s.f208 != -1 {
        f.f314 = 1;
        loop {
            let at = f.sides[p].sc.at;
            let w = |k| word(d, c, at, k);
            let s = &mut f.sides[p].sc;
            match w(0) {
                -1 => {
                    s.f208 = -1;
                    break;
                }
                1 => {
                    s.at.word = s.at.word.wrapping_add(2);
                    if s.f210 < w(1) {
                        s.f208 = w(1);
                        if w(2) == -1 {
                            s.f208 = -1;
                        }
                        break;
                    }
                }
                _ => {
                    run(f, d, c, p);
                    let s = &mut f.sides[p].sc;
                    s.m1c = s.m18;
                    // an op the interpreter stops at without moving on (the game would hang here)
                    if s.at == at {
                        break;
                    }
                }
            }
        }
    }
    f.f314 = 0;
}

/// 0x28D7C8 / 0x293060: unless [64F388 + 2p] < 0, the move may end (+0x3B = 1 when no [64F260 + 2p]); no more waits.
pub(super) fn stop(s: &mut Side) {
    if s.sc.f388 >= 0 {
        if s.sc.f260 == 0 {
            s.b3b = 1;
        }
        s.sc.f1f0 = 0;
    }
}

/// 0x2933C0 (per motion step of 0x2930B8): counts [64F1A0 + 2p] down, sets the frame the waits run to by the count
/// mode [64F318 + p], runs the script through every wait before it (each run followed by 0x294150), and when the count
/// is out ends the mode and, with no wait left (or op 0x2F's [64F390] 2), lets the move end.
pub fn step(f: &mut Fight, d: [&Fighter; 2], c: &Common, p: usize) {
    let s = &mut f.sides[p].sc;
    let n = s.f1a0.wrapping_sub(1) as i16;
    s.f1a0 = n as u16;
    if s.f318 != 0 {
        let at = match s.f318 {
            2 => {
                let (a, k) = (s.f1f0 as i16, i32::from(n) + 1);
                // the game divides by n + 1 and the remaining frames (a MIPS div by 0 leaves 0 here)
                let q = |v: i32| v.checked_div(k).unwrap_or(0);
                if a == 1 {
                    q(i32::from(s.f328 as i16))
                } else {
                    i32::from(a) + q(i32::from(s.f328 as i16) - i32::from(a))
                }
            }
            4 => i32::from(s.f338) - (i32::from(n) - 3),
            3 => i32::from(s.f338) + i32::from(s.f230) - i32::from(n) - 1,
            _ => {
                let (a, k) = (i32::from(s.f340 as i16), i32::from(s.f330 as i16));
                let q = ((a - i32::from(n)) * a + a).checked_div(k).unwrap_or(0);
                let v = (q as f32 + 0.5) as i32;
                (v as f32 * s.f320 + 0.5) as i32 + i32::from(s.f328) - 1
            }
        } as i16;
        let at = if at > 0 { at } else { 1 };
        let lim = s.f350 as i16;
        s.f1f0 = if lim != 0 && lim < at { lim } else { at } as u16;
        loop {
            let s = &mut f.sides[p].sc;
            if s.f208 == -1 || s.f208 >= s.f1f0 as i16 {
                break;
            }
            s.f208 = -1;
            run(f, d, c, p);
            let s = &mut f.sides[p];
            s.sc.m1c = s.sc.m18;
            commit(s);
        }
    }
    let s = &mut f.sides[p];
    if s.sc.f1a0 != 0 {
        return;
    }
    (s.sc.f318, s.sc.f160) = (0, 0);
    if s.sc.f220 != 0 && s.state == 0 && (0xC6..=0xC7).contains(&s.action) {
        s.sc.f220 = 0;
    }
    if s.sc.f208 == -1 && s.mp.root[0].on == 0 {
        stop(s);
    } else if s.sc.f390 == 2 {
        s.sc.f390 = 0;
        stop(s);
    }
}

/// 0x294150 (after each script run of the wait step): the script's flags into the player struct.
pub(super) fn commit(s: &mut Side) {
    if s.sc.f280 != 0 {
        s.b39 = 1;
    }
    for (flag, to) in [(&mut s.sc.f268, &mut s.b48), (&mut s.sc.f270, &mut s.b49), (&mut s.sc.f278, &mut s.b65)] {
        if *flag != 0 {
            (*flag, *to) = (0, 1);
        }
    }
    if s.sc.f250 != 0 {
        (s.sc.f250, s.b34) = (0, s.b34 ^ 1);
    }
    if s.sc.f2b0 != 0 {
        (s.b55, s.sc.f2b0) = (s.sc.f2b0, 0);
    }
    if s.sc.f138 == 2 {
        (s.sc.f138, s.sc.f130) = (3, i16::from(s.b3a) as u16);
    }
}

/// The ops' lengths in words (every script of the pack's fighters steps to its -1 with them).
pub fn len(op: u16) -> Option<u16> {
    Some(match op {
        0x4C => 4,
        0 | 0x2E | 0x41 | 0x45 | 0x4D | 0x53 | 0x7782 => 3,
        1..=3
        | 8
        | 0xA
        | 0xC
        | 0xD
        | 0x11
        | 0x12
        | 0x14
        | 0x15
        | 0x1F..=0x22
        | 0x24..=0x2A
        | 0x2D
        | 0x31
        | 0x32
        | 0x34..=0x38
        | 0x3B..=0x3F
        | 0x42
        | 0x46
        | 0x47
        | 0x49..=0x4B
        | 0x51
        | 0x52
        | 0x55..=0x5B
        | 0x5E
        | 0x6800
        | 0x6801
        | 0x6900
        | 0x6901
        | 0x7781 => 2,
        4..=7
        | 9
        | 0xB
        | 0xE..=0x10
        | 0x13
        | 0x16..=0x1D
        | 0x23
        | 0x2B
        | 0x2C
        | 0x2F
        | 0x30
        | 0x33
        | 0x39
        | 0x3A
        | 0x40
        | 0x43
        | 0x44
        | 0x48
        | 0x4E..=0x50
        | 0x54
        | 0x5C
        | 0x5D
        | 0x6666
        | 0x6802
        | 0x6803
        | 0x6902
        | 0x6903 => 1,
        _ => return None,
    })
}

/// A word of the script at `at` + `k` (-1, the end, past it).
pub(super) fn word(d: [&Fighter; 2], c: &Common, at: At, k: u16) -> i16 {
    let id = usize::from(at.id);
    let script = if at.bin == 2 { c.scripts.get(id) } else { d.get(usize::from(at.bin)).and_then(|f| f.scripts.get(id)) };
    script.and_then(|s| s.get(usize::from(at.word.wrapping_add(k)))).copied().unwrap_or(-1)
}

/// 0x29B880 (the motion task's prep, 0x29B7E8, unless [64E452]): both players' sound queues emptied (the sound task
/// played them the frame before).
pub fn reset_sounds(f: &mut Fight) {
    if f.e452 == 0 {
        empty_sounds(f);
    }
}

/// 0x29B880: both players' sound queues emptied.
pub(super) fn empty_sounds(f: &mut Fight) {
    for s in &mut f.sides {
        let c = &mut s.sc;
        (c.sn, c.s4, c.sounds, c.s1c, c.s20, c.s22, c.s24) = (0, 0, [0xFFFF; 4], 0xFF, 0xFFFF, 0, 0xFF);
    }
}

/// 0x291DC0 / 0x291E80 / 0x292630: clears the hit parts `slots` and sets those of `list` ([slot, b0, b1]).
pub(super) fn hit_parts<const N: usize>(slots: &mut [[u8; 2]; N], list: Option<&Vec<[u8; 3]>>) {
    *slots = [[0; 2]; N];
    for &[i, a, b] in list.into_iter().flatten() {
        if let Some(x) = slots.get_mut(usize::from(i)) {
            *x = [a, b];
        }
    }
}

/// 0x28F960 / 0x28F8A8: asks for sound `id` unless the if-flags are set or that kind of sound is off; 0x29CA40 queues
/// at most 4 a frame.
fn sound(s: &mut Side, id: u32) {
    let off = if id < 0x1000 { u16::from(s.sc.x0818) } else { s.sc.e590 };
    if s.sc.f3e8[0] != 0 || s.sc.f3f0[0] != 0 || off != 0 {
        return;
    }
    // shortcut: with [64EF5C] == 0 the game also starts it at once (0x2B0928 / 0x2B0A88); the sound phase adds that
    if let Some(at) = s.sc.sounds.get_mut(s.sc.sn as usize) {
        *at = id;
        s.sc.sn += 1;
    }
}

/// Op 0x53: 0x231A70 ([64E258 / 64E260 + the bin slot +0x61]) and 0x29CAC0 (the sound record's +0x20 / +0x22).
pub(super) fn op_53(f: &mut Fight, p: usize, a: u16, b: u16) {
    let slot = usize::from(f.sides[p].b61);
    if let (Some(x), Some(y)) = (f.e258.get_mut(slot), f.e260.get_mut(slot)) {
        (*x, *y) = (a as u8, b as u8);
    }
    let s = &mut f.sides[p];
    (s.sc.s20, s.sc.s22) = (a, b);
}

/// 0x28FB08 (ops 0x2E / 0x4C): which of the two voice bytes [64F300 + 2p] / [64F301 + 2p] (2: both) takes `v`; `k`
/// counts from the other side when [64E440 + 2p] is -1; character 0x11 only has the second. The bytes are the hands'
/// poses: the hands it asks (0x23B738's `k`) are returned.
fn voice_pick(s: &mut Side, k: i16, v: i16) -> Option<i16> {
    let k = if s.sc.e440 != -1 { k } else { k ^ 1 };
    if s.chr == 0x11 {
        if k == 0 {
            return None;
        }
        s.sc.f300[1] = v as u8;
        Some(1)
    } else if k >= 2 {
        s.sc.f300 = [v as u8; 2];
        Some(2)
    } else {
        *s.sc.f300.get_mut(usize::try_from(k).ok()?)? = v as u8;
        Some(k)
    }
}
