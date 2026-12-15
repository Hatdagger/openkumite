//! The PS2 game's code at 0x13f000..0x142000, ported (engine addition): see `prog` for the conventions.
//!
//! What lives here: the debug lines of a fighter's special/jump/throw attack; the replay buffer of the fight's
//! "instant replay" (op 2b): five snapshots at 0x20ebf8 (0xb0 bytes each) of both fighters' models and the stage's
//! state, the pad history buffers at gp - 0x5f80, the replay's state block at 0x20ef68 and its screen overlays
//! (fade, the "REPLAY" text); op 28's camera targets (a block whose eye / look-at points are blended between two
//! keyed points, 0x140bb8.. and 0x141064) and the fight camera that follows both fighters (0x141e34).
//!
//! State: none (the game's memory)

use super::super::Machine;

/// The replay snapshots: 5 x 0xb0 bytes. Each: +0 a word, +4 a half (the snapshot's frame, -1 none), +6 a half (the
/// stage's word +0x10), then (buffer, size) pairs of the copied model and stage data.
const SNAPS: u32 = 0x0020_ebf8;
/// A snapshot's size.
const SNAP: u32 = 0xb0;
/// The replay's state block: +0 the state, +4 the next snapshot, +8 the last recorded frame, +0xc the frame cursor,
/// +0x10 the snapshot countdown, +0x14 a word set by 0x140b10, +0x24..+0x2c three words of the stage, +0x30 the
/// stage object.
const REPLAY: u32 = 0x0020_ef68;
/// The stage object (REPLAY + 0x30).
const REPLAY_STAGE: u32 = 0x0020_ef98;
/// The two pad history buffers (gp - 0x5f80, gp - 0x5f7c), 0x708 halves each.
const PAD_HISTORY: u32 = 0x0020_df70;
/// The memory pool.
const POOL: u32 = 0x001f_4e78;
/// The two fighters' model objects (0x1f5288 + 0x270, + 0x274).
const FIGHTER1: u32 = 0x001f_54f8;
const FIGHTER2: u32 = 0x001f_54fc;
/// The screen state block (system variable 0x31).
const SCREEN: u32 = 0x001f_4070;
/// The pause word (system variable 0x3b).
const PAUSE: u32 = 0x001f_4058;
/// The camera's view block (0x170dc0 / 0x171eb4 take it).
const VIEW: u32 = 0x001f_4550;
/// The program's sine table pointer (gp - 0x7a1c).
const SINE_TABLE: u32 = 0x0020_c4d4;
/// Where 0x141e34 keeps the two points 0x141c74 writes (its stack frame in the game; engine choice: a fixed spot
/// above the heap).
const FRAME_141E34: u32 = 0x01ee_0000;

fn add4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

fn sub4(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

fn scale4(a: [f32; 4], s: f32) -> [f32; 4] {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s]
}

/// The VU0 length of xyz: (x*x + y*y) + z*z, square root.
fn len3(a: [f32; 4]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// The VU0 normalize (VSQRT, VDIV 1/len, VMULq.xyz into a zeroed register): w is 0.
fn norm3(a: [f32; 4]) -> [f32; 4] {
    let q = 1.0 / len3(a);
    [a[0] * q, a[1] * q, a[2] * q, 0.0]
}

/// The VU0 blend `a * f + b * (1 - f)` (VMULAx / VMADDx).
fn blend4(a: [f32; 4], b: [f32; 4], f: f32) -> [f32; 4] {
    let g = 1.0 - f;
    [a[0] * f + b[0] * g, a[1] * f + b[1] * g, a[2] * f + b[2] * g, a[3] * f + b[3] * g]
}

/// The VU0 matrix (four columns) times a vector (VMULAx / VMADDAy / VMADDAz / VMADDw).
fn mat_vec(m: [[f32; 4]; 4], v: [f32; 4]) -> [f32; 4] {
    let mut o = [0.0; 4];
    for (i, o) in o.iter_mut().enumerate() {
        *o = m[0][i] * v[0] + m[1][i] * v[1] + m[2][i] * v[2] + m[3][i] * v[3];
    }
    o
}

#[allow(unused_variables, clippy::too_many_arguments)]
impl Machine {
    /// A 16-byte move (lq / sq: the addresses' low 4 bits ignored).
    fn quad_copy(&mut self, dst: u32, src: u32) {
        self.ram.copy(dst & !15, src & !15, 16);
    }

    /// A 16-byte load (lq / lqc2).
    fn quad(&self, a: u32) -> [f32; 4] {
        self.ram.rv4(a & !15)
    }

    /// A 16-byte store (sq / sqc2).
    fn set_quad(&mut self, a: u32, v: [f32; 4]) {
        self.ram.wv4(a & !15, v);
    }

    /// 0x13f064: the debug line of a fighter's special attack (its code, kind and frame).
    pub(crate) fn f_13f064(&mut self, a0: u32) {
        let _ = (self.ram.r32(a0 + 0x500), self.ram.ri16(a0 + 0x504), self.ram.ri16(a0 + 0x506));
        self.f_10feb0(0x001f_ed88);
    }

    /// 0x13f094: the debug line of a fighter's jump attack.
    pub(crate) fn f_13f094(&mut self, a0: u32) {
        let _ = (self.ram.r32(a0 + 0x7e8), self.ram.ri16(a0 + 0x7ec), self.ram.ri16(a0 + 0x7ee));
        self.f_10feb0(0x001f_eda0);
    }

    /// 0x13f0c4: the debug line of a fighter's throw (with its counter +0x2b0).
    pub(crate) fn f_13f0c4(&mut self, a0: u32) {
        let _ = (self.ram.r32(a0 + 0x7d8), self.ram.ri16(a0 + 0x7dc), self.ram.ri16(a0 + 0x7de), self.ram.r32(a0 + 0x2b0));
        self.f_10feb0(0x001f_edb8);
    }

    /// 0x13f0f8: the replay set up for the stage object a0 (none: only the state cleared): its task (0x13f82c, with
    /// the word a1), the stage's three words, the snapshots emptied and the two pad history buffers allocated.
    pub(crate) fn f_13f0f8(&mut self, a0: u32, a1: u32) {
        for k in 0..8 {
            self.ram.w32(REPLAY + k * 4, 0);
        }
        self.ram.w32(REPLAY_STAGE, a0);
        if a0 == 0 {
            return;
        }
        let t = self.f_1248ac(0x1e, 0x0013_f82c, 8);
        self.ram.w32(t, 0);
        self.ram.w32(t + 4, a1);
        let v = self.ram.r32(a0 + 0x14);
        self.ram.w32(REPLAY + 0x24, v);
        let v = self.ram.r32(a0 + 0x18);
        self.ram.w32(REPLAY + 0x28, v);
        let v = self.ram.r32(a0 + 0x1c);
        self.ram.w32(REPLAY + 0x2c, v);
        for i in 0..5 {
            let e = SNAPS + i * SNAP;
            self.ram.w32(e, 0);
            self.ram.w16(e + 4, 0xffff);
            for o in [0x88, 0x90, 0x94, 0xa0, 0xa4] {
                self.ram.w32(e + o, 0);
            }
            for j in 0..2 {
                let f = e + j * 0x40;
                for o in [0x8, 0x30, 0x34, 0x38] {
                    self.ram.w32(f + o, 0);
                }
                for k in 0..2 {
                    self.ram.w32(f + 0x10 + k * 4, 0);
                    self.ram.w32(f + 0x20 + k * 4, 0);
                }
            }
        }
        let b = self.f_123544(POOL, 0xe10);
        self.ram.w32(PAD_HISTORY, b);
        let b = self.f_123544(POOL, 0xe10);
        self.ram.w32(PAD_HISTORY + 4, b);
    }

    /// 0x13f2ec: the replay's buffers given back to the pool (the snapshots' and the pad histories).
    pub(crate) fn f_13f2ec(&mut self) {
        self.ram.w32(REPLAY, 0);
        for i in 0..5 {
            let e = SNAPS + i * SNAP;
            for o in [0x88, 0x90, 0x94, 0xa0, 0xa4] {
                let b = self.ram.r32(e + o);
                if b != 0 {
                    self.f_123424(POOL, b);
                }
            }
            for j in 0..2 {
                let f = e + j * 0x40;
                for o in [0x8, 0x30, 0x34, 0x38] {
                    let b = self.ram.r32(f + o);
                    if b != 0 {
                        self.f_123424(POOL, b);
                    }
                }
                for k in 0..2 {
                    for o in [0x10, 0x20] {
                        let b = self.ram.r32(f + o + k * 4);
                        if b != 0 {
                            self.f_123424(POOL, b);
                        }
                    }
                }
            }
        }
        let b = self.ram.r32(PAD_HISTORY);
        self.f_123424(POOL, b);
        let b = self.ram.r32(PAD_HISTORY + 4);
        self.f_123424(POOL, b);
    }

    /// The screen's packed origin (x | y << 32) the replay overlays are drawn at.
    fn replay_origin(&self) -> u64 {
        let y = self.ram.ri16(SCREEN + 0x14a) as i64 as u64;
        let x = self.ram.ri16(SCREEN + 0x148) as i32 as u32 as u64;
        (y << 32) | x
    }

    /// 0x13f588: the replay's screen overlays: a0 0 the dark backdrop (screen flag 2); a0 1 the fade (flag 4,
    /// counting down +0x1fc) and the "REPLAY" sign (flag 1).
    pub(crate) fn f_13f588(&mut self, a0: u32) -> u32 {
        const TOP: u64 = 0x00ff_ffff_0000_0000;
        const SIZE: u64 = (0x1c0 << 32) | 0x280;
        if a0 == 0 {
            if self.ram.r32(SCREEN + 0x1f8) & 2 != 0 {
                self.f_11176c(0, 5);
                self.f_111e68(0, 0, 0, 0);
                let o = self.replay_origin();
                self.f_114eb8(TOP, o, SIZE, 0xe080_8080);
                self.f_11c2d8();
            }
        } else if a0 == 1 {
            if self.ram.r32(SCREEN + 0x1f8) & 4 != 0 {
                let n = self.ram.ri32(SCREEN + 0x1fc);
                let alpha = if n < 0xb { n.wrapping_shl(7) / 10 } else { 0x80 };
                let n = n.wrapping_sub(1);
                self.ram.wi32(SCREEN + 0x1fc, n);
                if n == 0 {
                    let f = self.ram.r32(SCREEN + 0x1f8);
                    self.ram.w32(SCREEN + 0x1f8, f & !4);
                }
                self.f_11176c(0, 5);
                self.f_111e68(0, 0, 0, 0);
                self.f_112f24(1);
                let o = self.replay_origin();
                self.f_114eb8(TOP, o, SIZE, ((alpha as u32) << 24) | 0x00ff_ffff);
                self.f_112f24(0);
                self.f_11c2d8();
            }
            if self.ram.r32(SCREEN + 0x1f8) & 1 != 0 {
                self.f_11176c(0, 5);
                self.f_111e68(0, 0, 0, 0);
                self.f_112f24(1);
                let t = 0x001f_4d70;
                self.ram.w32(t + 0xac, t + 0xb4);
                self.ram.w32(t + 0xb4, 0);
                let v = self.ram.r16(SCREEN + 0x1e8);
                self.ram.w16(t + 0xd0, v);
                self.ram.w16(t + 0xd2, 1);
                self.ram.w16(t + 0xd4, 10);
                self.ram.w8(t + 0xd6, 10);
                self.ram.w8(t + 0xd7, 10);
                self.ram.w32(t + 0x88, 4);
                self.ram.w32(t + 0x8c, 3);
                let v = (self.ram.ri16(SCREEN + 0x140) as i32).wrapping_sub(8);
                self.ram.wi32(t + 0x90, v);
                let v = (self.ram.ri16(SCREEN + 0x142) as i32).wrapping_sub(6);
                self.ram.wi32(t + 0x94, v);
                let o = self.replay_origin();
                self.f_1156c0(TOP, o, SIZE, 0x6c80_8080);
                self.f_112f24(0);
                self.f_11c2d8();
            }
        }
        0
    }

    /// 0x13f82c: the replay task's update (data a0: +0 its state, +4 a word; a1 the message): message bit 0 starts
    /// the ending (0xf0, then 0xf1 removes the task); each frame (not paused) the snapshot keeping (0x140618) and the
    /// backdrop.
    pub(crate) fn f_13f82c(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            if a1 & 1 != 0 {
                self.ram.w32(a0, 0xf0);
                return 1;
            }
            return 0;
        }
        let s = self.ram.ri32(a0);
        match s {
            0 | 1 => {
                if s == 0 {
                    self.ram.w32(a0, 1);
                }
                if self.ram.r16(PAUSE) == 0 {
                    let _ = self.ram.r32(a0 + 4);
                    self.f_140618();
                }
                self.f_13f588(0);
            }
            0xf0 => self.ram.w32(a0, 0xf1),
            0xf1 => self.f_1254ac(a0),
            _ => {}
        }
        0
    }

    /// 0x13f8e4: a2 bytes (whole 16-byte units, a2 / 16 of them) copied from a1 to a0 in quadwords: the odd units
    /// first, then blocks of 16.
    pub(crate) fn f_13f8e4(&mut self, a0: u32, a1: u32, a2: u32) {
        let n = a2 as i32;
        let q = (if n < 0 { n + 15 } else { n }) >> 4;
        let blocks = (if q < 0 { q + 15 } else { q }) >> 4;
        let rest = q - blocks * 16;
        let (mut d, mut s) = (a0, a1);
        for _ in 0..rest.max(0) {
            self.quad_copy(d, s);
            d = d.wrapping_add(16);
            s = s.wrapping_add(16);
        }
        for _ in 0..blocks.max(0) {
            for g in 0..4u32 {
                let v: Vec<[u8; 16]> = (0..4u32)
                    .map(|k| {
                        let mut b = [0u8; 16];
                        b.copy_from_slice(self.ram.slice((s.wrapping_add(g * 0x40 + k * 16)) & !15, 16));
                        b
                    })
                    .collect();
                for (k, b) in v.iter().enumerate() {
                    self.ram.write(d.wrapping_add(g * 0x40 + k as u32 * 16) & !15, b);
                }
            }
            d = d.wrapping_add(0x100);
            s = s.wrapping_add(0x100);
        }
    }

    /// A snapshot's buffer (+slot) filled from the data at `src` (its size at +size).
    fn snap_save(&mut self, e: u32, slot: u32, size: u32, src: u32) {
        let (d, n) = (self.ram.r32(e + slot), self.ram.r32(e + size));
        self.f_13f8e4(d, src, n);
    }

    /// The data at `dst` restored from a snapshot's buffer `src` (its size at +size).
    fn snap_load(&mut self, e: u32, dst: u32, src: u32, size: u32) {
        let n = self.ram.r32(e + size);
        self.f_13f8e4(dst, src, n);
    }

    /// The header of snapshot e: a3, the frame a1, the stage's +0x10.
    fn snap_header(&mut self, e: u32, a1: u32, a3: u32) {
        self.ram.w32(e, a3);
        self.ram.w16(e + 4, a1 as u16);
        let st = self.ram.r32(REPLAY_STAGE);
        let v = self.ram.r16(st + 0x10);
        self.ram.w16(e + 6, v);
    }

    /// The stage's part of a snapshot saved (its object's +0xc's data, +0x54, +0x5c, +0x60, +0x64).
    fn snap_save_stage(&mut self, e: u32, s: u32) {
        let p = self.ram.r32(self.ram.r32(s + 0xc) + 0x18);
        self.snap_save(e, 0x88, 0x8c, p);
        let p = self.ram.r32(s + 0x54);
        self.snap_save(e, 0x90, 0x98, p);
        let p = self.ram.r32(s + 0x5c);
        self.snap_save(e, 0x94, 0x9c, p);
        let p = self.ram.r32(s + 0x60);
        self.snap_save(e, 0xa0, 0xa8, p);
        let p = self.ram.r32(s + 0x64);
        self.snap_save(e, 0xa4, 0xac, p);
    }

    /// The stage's part of a snapshot restored.
    fn snap_load_stage(&mut self, e: u32, s: u32) {
        let d = self.ram.r32(self.ram.r32(s + 0xc) + 0x18);
        let b = self.ram.r32(e + 0x88);
        self.snap_load(e, d, b, 0x8c);
        for (o, slot, size) in [(0x54, 0x90, 0x98), (0x5c, 0x94, 0x9c), (0x60, 0xa0, 0xa8), (0x64, 0xa4, 0xac)] {
            let d = self.ram.r32(s + o);
            let b = self.ram.r32(e + slot);
            self.snap_load(e, d, b, size);
        }
    }

    /// 0x13f9f4: snapshot a0 taken (frame a1, word a3): the fighters' model data (by their current form, +0x12's
    /// low bits: the human's +0x34 / +0x40 or the beast's +0x6c / +0x78) and the stage's.
    pub(crate) fn f_13f9f4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let e = a0.wrapping_mul(SNAP).wrapping_add(SNAPS);
        let m1 = self.ram.r32(FIGHTER1);
        let m2 = self.ram.r32(FIGHTER2);
        let s = self.ram.r32(self.ram.r32(REPLAY_STAGE) + 0x2c);
        self.snap_header(e, a1, a3);
        for (m, base) in [(m1, 0), (m2, 0x40)] {
            let p = self.ram.r32(self.ram.r32(m + 0x1c) + 0x18);
            self.snap_save(e, base + 0x8, base + 0xc, p);
            if self.ram.r16(m + 0x12) & 0xf == 0 {
                let p = self.ram.r32(m + 0x34);
                self.snap_save(e, base + 0x10, base + 0x18, p);
                let p = self.ram.r32(m + 0x40);
                self.snap_save(e, base + 0x20, base + 0x28, p);
            } else {
                let p = self.ram.r32(m + 0x6c);
                self.snap_save(e, base + 0x14, base + 0x1c, p);
                let p = self.ram.r32(m + 0x78);
                self.snap_save(e, base + 0x24, base + 0x2c, p);
            }
            let p = self.ram.r32(m + 0x150);
            self.snap_save(e, base + 0x30, base + 0x3c, p);
        }
        self.snap_save_stage(e, s);
    }

    /// A fighter's model's two motion objects (+0x154, +0x158) told a1 (0x125e60).
    fn snap_motions(&mut self, m: u32, a1: u32) {
        let o = self.ram.r32(m + 0x154);
        if o != 0 {
            self.f_125e60(o, a1);
        }
        let o = self.ram.r32(m + 0x158);
        if o != 0 {
            self.f_125e60(o, a1);
        }
    }

    /// 0x13fbac: snapshot a0 put back (the fighters' current form's data; the other form's from snapshot 3), the
    /// stage's word +0x10 restored: the snapshot's frame.
    pub(crate) fn f_13fbac(&mut self, a0: u32) -> u32 {
        let e = a0.wrapping_mul(SNAP).wrapping_add(SNAPS);
        let m1 = self.ram.r32(FIGHTER1);
        let m2 = self.ram.r32(FIGHTER2);
        let s = self.ram.r32(self.ram.r32(REPLAY_STAGE) + 0x2c);
        let e3 = SNAPS + 3 * SNAP;
        for (m, base) in [(m1, 0), (m2, 0x40)] {
            self.snap_motions(m, 0);
            let d = self.ram.r32(self.ram.r32(m + 0x1c) + 0x18);
            let b = self.ram.r32(e + base + 0x8);
            self.snap_load(e, d, b, base + 0xc);
            if self.ram.r16(m + 0x12) & 0xf == 0 {
                let d = self.ram.r32(m + 0x34);
                let b = self.ram.r32(e + base + 0x10);
                self.snap_load(e, d, b, base + 0x18);
                let d = self.ram.r32(m + 0x40);
                let b = self.ram.r32(e + base + 0x20);
                self.snap_load(e, d, b, base + 0x28);
                let d = self.ram.r32(m + 0x6c);
                let b = self.ram.r32(e3 + base + 0x14);
                self.snap_load(e, d, b, base + 0x1c);
                let d = self.ram.r32(m + 0x78);
                let b = self.ram.r32(e3 + base + 0x24);
                self.snap_load(e, d, b, base + 0x2c);
            } else {
                let d = self.ram.r32(m + 0x34);
                let b = self.ram.r32(e3 + base + 0x10);
                self.snap_load(e, d, b, base + 0x18);
                let d = self.ram.r32(m + 0x40);
                let b = self.ram.r32(e3 + base + 0x20);
                self.snap_load(e, d, b, base + 0x28);
                let d = self.ram.r32(m + 0x6c);
                let b = self.ram.r32(e + base + 0x14);
                self.snap_load(e, d, b, base + 0x1c);
                let d = self.ram.r32(m + 0x78);
                let b = self.ram.r32(e + base + 0x24);
                self.snap_load(e, d, b, base + 0x2c);
            }
            let d = self.ram.r32(m + 0x150);
            let b = self.ram.r32(e + base + 0x30);
            self.snap_load(e, d, b, base + 0x3c);
            self.snap_motions(m, 1);
        }
        self.snap_load_stage(e, s);
        self.snap_restore_word(e)
    }

    /// The stage's word +0x10 from snapshot e: the snapshot's frame (sign-extended).
    fn snap_restore_word(&mut self, e: u32) -> u32 {
        let st = self.ram.r32(REPLAY_STAGE);
        let v = self.ram.ri16(e + 6) as i32;
        self.ram.wi32(st + 0x10, v);
        self.ram.ri16(e + 4) as i32 as u32
    }

    /// 0x13feb4: snapshot a0 taken whole (frame a1, word a3): both forms of both fighters and the stage.
    pub(crate) fn f_13feb4(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let e = a0.wrapping_mul(SNAP).wrapping_add(SNAPS);
        let m1 = self.ram.r32(FIGHTER1);
        let m2 = self.ram.r32(FIGHTER2);
        let s = self.ram.r32(self.ram.r32(REPLAY_STAGE) + 0x2c);
        self.snap_header(e, a1, a3);
        for (m, base) in [(m1, 0), (m2, 0x40)] {
            let p = self.ram.r32(self.ram.r32(m + 0x1c) + 0x18);
            self.snap_save(e, base + 0x8, base + 0xc, p);
            for (o, slot, size) in [(0x34, 0x10, 0x18), (0x6c, 0x14, 0x1c), (0x40, 0x20, 0x28), (0x78, 0x24, 0x2c), (0x150, 0x30, 0x3c)] {
                let p = self.ram.r32(m + o);
                self.snap_save(e, base + slot, base + size, p);
            }
        }
        self.snap_save_stage(e, s);
    }

    /// 0x140044: snapshot a0 put back whole: the snapshot's frame.
    pub(crate) fn f_140044(&mut self, a0: u32) -> u32 {
        let e = a0.wrapping_mul(SNAP).wrapping_add(SNAPS);
        let m1 = self.ram.r32(FIGHTER1);
        let m2 = self.ram.r32(FIGHTER2);
        let s = self.ram.r32(self.ram.r32(REPLAY_STAGE) + 0x2c);
        for (m, base) in [(m1, 0), (m2, 0x40)] {
            self.snap_motions(m, 0);
            let d = self.ram.r32(self.ram.r32(m + 0x1c) + 0x18);
            let b = self.ram.r32(e + base + 0x8);
            self.snap_load(e, d, b, base + 0xc);
            for (o, slot, size) in [(0x34, 0x10, 0x18), (0x6c, 0x14, 0x1c), (0x40, 0x20, 0x28), (0x78, 0x24, 0x2c), (0x150, 0x30, 0x3c)] {
                let d = self.ram.r32(m + o);
                let b = self.ram.r32(e + base + slot);
                self.snap_load(e, d, b, base + size);
            }
            self.snap_motions(m, 1);
        }
        self.snap_load_stage(e, s);
        self.snap_restore_word(e)
    }

    /// A snapshot buffer allocated if missing: its size from 0x123d74 on `src`.
    fn snap_alloc(&mut self, e: u32, slot: u32, size: u32, src: u32) {
        if self.ram.r32(e + slot) != 0 {
            return;
        }
        let n = self.f_123d74(POOL, src);
        self.ram.w32(e + size, n);
        let b = self.f_1236a4(POOL, n);
        self.ram.w32(e + slot, b);
    }

    /// 0x14027c: the five snapshots' buffers allocated (those missing), their frames cleared.
    pub(crate) fn f_14027c(&mut self) {
        let m1 = self.ram.r32(FIGHTER1);
        let m2 = self.ram.r32(FIGHTER2);
        let s = self.ram.r32(self.ram.r32(REPLAY_STAGE) + 0x2c);
        for i in 0..5 {
            let e = SNAPS + i * SNAP;
            self.ram.w16(e + 4, 0xffff);
            for (m, base) in [(m1, 0), (m2, 0x40)] {
                if self.ram.r32(e + base + 0x8) == 0 {
                    let p = self.ram.r32(self.ram.r32(m + 0x1c) + 0x18);
                    self.snap_alloc(e, base + 0x8, base + 0xc, p);
                }
                for (o, slot, size) in [(0x34, 0x10, 0x18), (0x6c, 0x14, 0x1c), (0x40, 0x20, 0x28), (0x78, 0x24, 0x2c), (0x150, 0x30, 0x3c)] {
                    if self.ram.r32(e + base + slot) == 0 {
                        let p = self.ram.r32(m + o);
                        self.snap_alloc(e, base + slot, base + size, p);
                    }
                }
            }
            if self.ram.r32(e + 0x88) == 0 {
                let p = self.ram.r32(self.ram.r32(s + 0xc) + 0x18);
                self.snap_alloc(e, 0x88, 0x8c, p);
            }
            if self.ram.r32(e + 0x90) == 0 {
                let n = self.ram.r32(s + 0x50) << 4;
                self.ram.w32(e + 0x98, n);
                let b = self.f_1236a4(POOL, n);
                self.ram.w32(e + 0x90, b);
            }
            if self.ram.r32(e + 0x94) == 0 {
                let n = self.ram.r32(s + 0x58).wrapping_mul(0x30);
                self.ram.w32(e + 0x9c, n);
                let b = self.f_1236a4(POOL, n);
                self.ram.w32(e + 0x94, b);
            }
            for (o, slot, size) in [(0x60, 0xa0, 0xa8), (0x64, 0xa4, 0xac)] {
                if self.ram.r32(e + slot) == 0 {
                    let p = self.ram.r32(s + o);
                    self.snap_alloc(e, slot, size, p);
                }
            }
        }
    }

    /// 0x140618: the replay's recording each frame: state 1 a snapshot every 20 frames into the three-slot ring,
    /// state 6 one at once (word 1) then 360 frames to the next and state 1; states 1..6 count the frame.
    pub(crate) fn f_140618(&mut self) {
        let st = self.ram.r32(REPLAY);
        match st {
            1 => {
                let n = self.ram.ri32(REPLAY + 0x10);
                if n != 0 {
                    self.ram.wi32(REPLAY + 0x10, n.wrapping_sub(1));
                } else {
                    let (i, f) = (self.ram.r32(REPLAY + 4), self.ram.r32(REPLAY + 0xc));
                    self.f_13f9f4(i, f, 0, 0);
                    self.ram.w32(REPLAY + 0x10, 0x14);
                    let i = self.ram.ri32(REPLAY + 4).wrapping_add(1);
                    self.ram.wi32(REPLAY + 4, i);
                    if i >= 3 {
                        self.ram.w32(REPLAY + 4, 0);
                    }
                }
            }
            2..=5 => {}
            6 => {
                let (i, f) = (self.ram.r32(REPLAY + 4), self.ram.r32(REPLAY + 0xc));
                self.f_13f9f4(i, f, 0, 1);
                self.ram.w32(REPLAY + 0x10, 0x168);
                let i = self.ram.ri32(REPLAY + 4).wrapping_add(1);
                self.ram.wi32(REPLAY + 4, i);
                if i >= 3 {
                    self.ram.w32(REPLAY + 4, 0);
                }
                self.ram.w32(REPLAY, 1);
            }
            _ => return,
        }
        let f = self.ram.r32(REPLAY + 0xc).wrapping_add(1);
        self.ram.w32(REPLAY + 0xc, f);
    }

    /// The frame cursor wrapped to the pad history's 0x708 entries.
    fn replay_cursor(&mut self) -> u32 {
        if self.ram.ri32(REPLAY + 0xc) >= 0x708 {
            self.ram.w32(REPLAY + 0xc, 0);
        }
        self.ram.r32(REPLAY + 0xc)
    }

    /// 0x1406fc: pad a0's buttons a1 through the replay: recording (states 1, 2) stores them in the history; playing
    /// (3, 5) gives the recorded ones instead, until the last recorded frame (state 3 then stops at 4 giving 0,
    /// state 5 goes back to recording); state 4 gives 0, others a1 itself.
    pub(crate) fn f_1406fc(&mut self, a0: u32, a1: u32) -> u32 {
        let a1 = a1 & 0xffff;
        let buf = self.ram.r32(PAD_HISTORY + a0.wrapping_mul(4));
        let st = self.ram.r32(REPLAY);
        match st {
            1 | 2 => {}
            3 => {
                let c = self.replay_cursor();
                let v = self.ram.r16(buf.wrapping_add(c.wrapping_mul(2))) as u32;
                if c != self.ram.r32(REPLAY + 8) {
                    return v;
                }
                self.ram.w32(REPLAY, 4);
                return 0;
            }
            4 => return 0,
            5 => {
                let c = self.replay_cursor();
                let v = self.ram.r16(buf.wrapping_add(c.wrapping_mul(2))) as u32;
                if c != self.ram.r32(REPLAY + 8) {
                    return v;
                }
                self.ram.w32(REPLAY, 1);
            }
            _ => return a1,
        }
        let c = self.replay_cursor();
        self.ram.w32(REPLAY + 8, c);
        self.ram.w16(buf.wrapping_add(c.wrapping_mul(2)), a1 as u16);
        a1
    }

    /// 0x14080c: the replay starts recording (state 2): its words cleared, the snapshots allocated, snapshot 3 taken.
    pub(crate) fn f_14080c(&mut self) {
        self.ram.w32(REPLAY, 2);
        for o in [4, 8, 0x10, 0xc, 0x14, 0x18, 0x1c] {
            self.ram.w32(REPLAY + o, 0);
        }
        self.f_14027c();
        let f = self.ram.r32(REPLAY + 0xc);
        self.f_13feb4(3, f, 0, 0);
    }

    /// 0x140870: the replay's state 1 (recording with snapshots).
    pub(crate) fn f_140870(&mut self) {
        self.ram.w32(REPLAY, 1);
    }

    /// 0x140880: the replay's state 2 (recording).
    pub(crate) fn f_140880(&mut self) {
        self.ram.w32(REPLAY, 2);
    }

    /// 0x140890: the replay off (state 0).
    pub(crate) fn f_140890(&mut self) {
        self.ram.w32(REPLAY, 0);
    }

    /// The replay's playback start (state 3) from the snapshot a0 back (negative: snapshot 3, the start).
    fn replay_rewind(&mut self, a0: u32) {
        if (a0 as i32) < 0 {
            let f = self.f_13fbac(3);
            self.ram.w32(REPLAY + 0xc, f);
        } else {
            let mut i = self.ram.ri32(REPLAY + 4);
            let n = (a0 as i32).wrapping_add(1);
            if n > 0 {
                i -= 1;
                let mut k = 0;
                loop {
                    if i <= -1 {
                        i = 2;
                    }
                    k += 1;
                    if k >= n {
                        break;
                    }
                    i -= 1;
                }
            }
            if i > 0 && self.ram.ri16(SNAPS + (i as u32) * SNAP + 4) < 0 {
                loop {
                    i -= 1;
                    if i <= 0 {
                        break;
                    }
                    if self.ram.ri16(SNAPS + (i as u32) * SNAP + 4) >= 0 {
                        break;
                    }
                }
            }
            let f = self.f_13fbac(i as u32).wrapping_add(1);
            self.ram.w32(REPLAY + 0xc, f);
            let st = self.ram.r32(REPLAY_STAGE);
            let v = self.ram.r32(st + 0x10).wrapping_sub(1);
            self.ram.w32(st + 0x10, v);
        }
        if self.ram.ri32(REPLAY + 0xc) < 0 {
            self.ram.w32(REPLAY + 0xc, 0x707);
        }
    }

    /// 0x14089c: the replay plays (state 3): the present taken as snapshot 4, then put back to the snapshot a0
    /// steps back (0x14089c's rewind).
    pub(crate) fn f_14089c(&mut self, a0: u32) {
        self.ram.w32(REPLAY, 3);
        let f = self.ram.r32(REPLAY + 0xc);
        self.f_13feb4(4, f, 0, 0);
        self.replay_rewind(a0);
    }

    /// 0x1409b4: the replay plays again (state 3) from the snapshot a0 steps back.
    pub(crate) fn f_1409b4(&mut self, a0: u32) {
        self.ram.w32(REPLAY, 3);
        self.replay_rewind(a0);
    }

    /// 0x140ab0: the replay off (state 0).
    pub(crate) fn f_140ab0(&mut self) {
        self.ram.w32(REPLAY, 0);
    }

    /// 0x140abc: the replay ends (state 0): the present (snapshot 4) put back.
    pub(crate) fn f_140abc(&mut self) {
        self.ram.w32(REPLAY, 0);
        let f = self.f_140044(4);
        self.ram.w32(REPLAY + 0xc, f);
    }

    /// 0x140af4: the replay's state set to a0, or (a0 negative) read.
    pub(crate) fn f_140af4(&mut self, a0: u32) -> u32 {
        if (a0 as i32) < 0 {
            return self.ram.ri16(REPLAY) as i32 as u32;
        }
        self.ram.w32(REPLAY, a0);
        0x0021_0000
    }

    /// 0x140b10: the replay's word +0x14 set to a0 (when a0 is not negative; negative reads it).
    pub(crate) fn f_140b10(&mut self, a0: u32) {
        if (a0 as i32) >= 0 {
            self.ram.w32(REPLAY + 0x14, a0);
        }
    }

    /// 0x140b2c: the replay's state block.
    pub(crate) fn f_140b2c(&mut self) -> u32 {
        REPLAY
    }

    /// 0x140b38: the replay's debug line (state, slot, frames, countdown).
    pub(crate) fn f_140b38(&mut self) {
        self.f_1ebbd8(0x001f_ee38);
    }

    /// 0x140b74: whether one of the first three snapshots has its word's bit 0 set.
    pub(crate) fn f_140b74(&mut self) -> u32 {
        let mut r = 0;
        for i in 0..3 {
            if self.ram.r32(SNAPS + i * SNAP) & 1 != 0 {
                r = 1;
            }
        }
        r
    }

    /// 0x140bb8: a camera target block a0 cleared (keys -1, steps 4, scales 1.0): a0.
    pub(crate) fn f_140bb8(&mut self, a0: u32) -> u32 {
        for o in (0..0x1c).step_by(4) {
            self.ram.w32(a0 + o, 0);
        }
        self.ram.w32(a0 + 0x1c, 0xffff_ffff);
        self.ram.w32(a0 + 0x20, 0xffff_ffff);
        self.ram.w32(a0 + 0x24, 0);
        self.ram.w32(a0 + 0x28, 4);
        self.ram.w32(a0 + 0x2c, 4);
        for o in [0x40, 0x44, 0x48, 0x4c] {
            self.ram.w32(a0 + o, 0);
        }
        for o in [0x30, 0x34, 0x38, 0x3c] {
            self.ram.wf32(a0 + o, 1.0);
        }
        for o in [0x50, 0x54, 0x58, 0x7c, 0x80] {
            self.ram.w32(a0 + o, 0);
        }
        for k in 0..4 {
            self.ram.w32(a0 + 0x84 + k * 4, 0);
        }
        for o in [0xf0, 0xf4, 0xf8, 0xfc] {
            self.ram.w32(a0 + o, 0);
        }
        a0
    }

    /// 0x140c70: nothing.
    pub(crate) fn f_140c70(&mut self) {}

    /// 0x140c78: a camera target block's list (+0x7c the count, +0x84.. the entries) from 0x137550 / 0x137438.
    pub(crate) fn f_140c78(&mut self, a0: u32) {
        let n = self.f_137550();
        self.ram.w32(a0 + 0x7c, n);
        if (n as i32) <= 0 {
            return;
        }
        let mut i = 0i32;
        loop {
            let v = self.f_137438(0, (i + 1) as u32);
            self.ram.w32(a0 + 0x84 + (i as u32) * 4, v);
            i += 1;
            if i >= self.ram.ri32(a0 + 0x7c) {
                break;
            }
        }
    }

    /// 0x140cf8: a camera target block's flag 8 set when its eye / look-at line meets either of the view's two
    /// clip records (0x1f4c30, 0x1f4c70).
    pub(crate) fn f_140cf8(&mut self, a0: u32) {
        // The program also passes 3 in t0 (0x171eb4's signature has four arguments).
        if self.f_171eb4(VIEW, a0 + 0xb0, a0 + 0xc0, 0x001f_4c30) != 0 {
            let f = self.ram.r32(a0);
            self.ram.w32(a0, f | 8);
        }
        if self.f_171eb4(VIEW, a0 + 0xb0, a0 + 0xc0, 0x001f_4c70) != 0 {
            let f = self.ram.r32(a0);
            self.ram.w32(a0, f | 8);
        }
    }

    /// 0x140d78: nothing.
    pub(crate) fn f_140d78(&mut self) {}

    /// 0x140d80: the point a0 between a1 (at step a3) and a2 (at step a4) at step a6, by the curve a5: 0 linear,
    /// -1 squared, -2 fourth power (all from the end), otherwise eased in and out over a5 steps at each end.
    pub(crate) fn f_140d80(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32) {
        let (start, end, mode, t) = (a3 as i32, a4 as i32, a5 as i32, a6 as i32);
        if t < start {
            self.quad_copy(a0, a1);
            return;
        }
        if t >= end {
            self.quad_copy(a0, a2);
            return;
        }
        let (a, b) = (self.quad(a1), self.quad(a2));
        if mode == 0 || mode == -1 || mode == -2 {
            let mut f = end.wrapping_sub(t) as f32 / end.wrapping_sub(start) as f32;
            if mode == -2 {
                f *= f;
            }
            if mode != 0 {
                f *= f;
            }
            self.set_quad(a0, blend4(a, b, f));
            return;
        }
        let half = end.wrapping_sub(start) / 2;
        let mid = end.wrapping_add(start) / 2;
        let d = scale4(sub4(b, a), 0.5);
        let m = scale4(add4(b, a), 0.5);
        let denom = mode.wrapping_mul(half.wrapping_mul(2).wrapping_sub(mode));
        let v = scale4(d, super::ps2_div(1.0, denom as f32));
        if t < start.wrapping_add(mode) {
            let u = t.wrapping_sub(start);
            let r = scale4(v, u.wrapping_mul(u) as f32);
            self.set_quad(a0, r);
            let r = add4(self.quad(a0), a);
            self.set_quad(a0, r);
        } else if t < end.wrapping_sub(mode) {
            let w = scale4(v, mode.wrapping_mul(2) as f32);
            let r = scale4(w, t.wrapping_sub(mid) as f32);
            self.set_quad(a0, r);
            let r = add4(self.quad(a0), m);
            self.set_quad(a0, r);
        } else if t < end {
            let u = t.wrapping_sub(end);
            let r = scale4(v, u.wrapping_mul(u).wrapping_neg() as f32);
            self.set_quad(a0, r);
            let r = add4(self.quad(a0), b);
            self.set_quad(a0, r);
        }
    }

    /// One of a camera target's keyed points from its angles (+ya, +xa, +ra times the scale at k): the direction
    /// (0x1211fc into +0x1a0) through the block's matrix +0x1b0 (flag set) or added to its base +0x1e0, into +dst.
    fn target_point(&mut self, a0: u32, ya: u32, xa: u32, ra: u32, k: u32, flag: u32, dst: u32) {
        let k = self.ram.rf32(k);
        let s1 = (self.ram.rf32(a0 + ya) * k) as i32;
        let s0 = (self.ram.rf32(a0 + xa) * k) as i32;
        let r = self.ram.rf32(a0 + ra);
        // The program passes the radius as a double in a3; 0x1211fc reads f12, which still holds it.
        let _ = self.f_1ea918(r);
        self.f_1211fc(a0 + 0x1a0, s1 as u32, s0 as u32, r);
        let v = self.quad(a0 + 0x1a0);
        let out = if self.ram.r32(a0 + 0x50) & flag != 0 {
            let m = [self.quad(a0 + 0x1b0), self.quad(a0 + 0x1c0), self.quad(a0 + 0x1d0), self.quad(a0 + 0x1e0)];
            mat_vec(m, v)
        } else {
            add4(self.quad(a0 + 0x1e0), v)
        };
        self.set_quad(a0 + dst, out);
    }

    /// 0x141064: a camera target block's step: its matrix (0x142c78), the eye's two keyed points (flags 0x800 / 4)
    /// and blend (flag 2, steps +0x74 up to +0x64) into +0xb0, the look-at's (0x1000 / 0x40, 0x20, +0x78 up to
    /// +0x68) into +0xc0, then the view set from them (flags 0x200, 0x400).
    pub(crate) fn f_141064(&mut self, a0: u32) {
        let s2 = a0;
        let t0 = (self.ram.r32(s2 + 0x50) & 0x100 != 0) as u32;
        let (b, c, d) = (self.ram.r32(s2 + 0x24), self.ram.r32(s2 + 0x1c), self.ram.r32(s2 + 0x20));
        self.f_142c78(s2 + 0x1b0, b, c, d, t0);
        let f = self.ram.r32(s2 + 0x50);
        if f & 1 != 0 {
            if f & 0x800 != 0 {
                self.ram.w32(s2 + 0x50, f & !0x800);
                self.target_point(s2, 0x164, 0x160, 0x168, 0x0020_bfcc, 8, 0x100);
            }
            if self.ram.r32(s2 + 0x50) & 4 != 0 {
                self.target_point(s2, 0x144, 0x140, 0x148, 0x0020_bfd0, 8, 0x120);
            }
            if self.ram.r32(s2 + 0x50) & 2 != 0 {
                let (a3, t0, t1, t2) = (self.ram.r32(s2 + 0x5c), self.ram.r32(s2 + 0x64), self.ram.r32(s2 + 0x6c), self.ram.r32(s2 + 0x74));
                self.f_140d80(s2 + 0xb0, s2 + 0x100, s2 + 0x120, a3, t0, t1, t2);
                let n = self.ram.ri32(s2 + 0x74);
                if n < self.ram.ri32(s2 + 0x64) {
                    self.ram.wi32(s2 + 0x74, n.wrapping_add(1));
                } else {
                    let f = self.ram.r32(s2 + 0x50);
                    self.ram.w32(s2 + 0x50, f & !2);
                }
            } else if self.ram.r32(s2 + 0x50) & 4 != 0 {
                self.quad_copy(s2 + 0xb0, s2 + 0x120);
            }
        }
        let f = self.ram.r32(s2 + 0x50);
        if f & 0x10 != 0 {
            if f & 0x1000 != 0 {
                self.ram.w32(s2 + 0x50, f & !0x1000);
                self.target_point(s2, 0x174, 0x170, 0x178, 0x0020_bfd4, 0x80, 0x110);
            }
            if self.ram.r32(s2 + 0x50) & 0x40 != 0 {
                self.target_point(s2, 0x154, 0x150, 0x158, 0x0020_bfd8, 0x80, 0x130);
            }
            if self.ram.r32(s2 + 0x50) & 0x20 != 0 {
                let (a3, t0, t1, t2) = (self.ram.r32(s2 + 0x60), self.ram.r32(s2 + 0x68), self.ram.r32(s2 + 0x70), self.ram.r32(s2 + 0x78));
                self.f_140d80(s2 + 0xc0, s2 + 0x110, s2 + 0x130, a3, t0, t1, t2);
                let n = self.ram.ri32(s2 + 0x78);
                if n < self.ram.ri32(s2 + 0x68) {
                    self.ram.wi32(s2 + 0x78, n.wrapping_add(1));
                } else {
                    let f = self.ram.r32(s2 + 0x50);
                    self.ram.w32(s2 + 0x50, f & !0x20);
                }
            } else if self.ram.r32(s2 + 0x50) & 0x40 != 0 {
                self.quad_copy(s2 + 0xc0, s2 + 0x130);
            }
        }
        // The program passes 5.0 as a double in t0; 0x170dc0 / 0x170fa0 read a float in f12.
        if self.ram.r32(s2 + 0x50) & 0x200 != 0 {
            self.f_170dc0(VIEW, s2 + 0xb0, s2 + 0xc0, s2 + 0x180, 5.0);
        }
        if self.ram.r32(s2 + 0x50) & 0x400 != 0 {
            self.f_170fa0(VIEW, s2 + 0xc0, s2 + 0xb0, s2 + 0x190, 5.0);
        }
    }

    /// 0x141a5c: the fight camera a0's modes from the two fighters a1, a2: who is in a special state (+0x12c sign,
    /// flags 0x40000 / 0x20000), flag 0x10 from +0x128 bit 26; a throw between them (one's +0x128 bit 30 with the
    /// other's bit 20) starts the shake (flag 0x110, zoom +0x38, a random turn +0x48), otherwise a running shake ends
    /// (0x1425fc).
    pub(crate) fn f_141a5c(&mut self, a0: u32, a1: u32, a2: u32) {
        let s0 = a0;
        if a1 == 0 || a2 == 0 {
            return;
        }
        let f = self.ram.r32(s0);
        let f = if (self.ram.r32(a1 + 0x12c) as i32) < 0 {
            f | 0x40000
        } else if (self.ram.r32(a2 + 0x12c) as i32) < 0 {
            f | 0x20000
        } else {
            f & 0xfff9_ffff
        };
        self.ram.w32(s0, f);
        if self.ram.r32(a1 + 0x128) & 0x0400_0000 != 0 {
            let f = self.ram.r32(s0);
            self.ram.w32(s0, f | 0x10);
        }
        if self.ram.r32(a2 + 0x128) & 0x0400_0000 != 0 {
            let f = self.ram.r32(s0);
            self.ram.w32(s0, f | 0x10);
        }
        let throw =
            (self.ram.r32(a1 + 0x128) & 0x4000_0000 != 0 && self.ram.r32(a2 + 0x128) & 0x10_0000 != 0) || (self.ram.r32(a2 + 0x128) & 0x4000_0000 != 0 && self.ram.r32(a1 + 0x128) & 0x10_0000 != 0);
        let v1 = self.ram.r32(s0);
        if !throw {
            if v1 & 0x100 != 0 {
                self.ram.w32(s0, v1 & 0xffff_feff);
                self.f_1425fc(s0);
                self.ram.wf32(s0 + 0x38, 1.0);
                self.ram.w32(s0 + 0x48, 0);
            }
            return;
        }
        if v1 & 0x600 != 0 {
            return;
        }
        if self.ram.rf32(s0 + 0x38) != 1.0 || self.ram.r32(s0 + 0x48) != 0 || v1 & 0x100 != 0 {
            return;
        }
        self.ram.w32(s0, v1 | 0x110);
        let z = if self.ram.r32(a1 + 0x12c) & 0x40000 != 0 || self.ram.r32(a2 + 0x12c) & 0x40000 != 0 { 1.25 } else { 2.0 };
        self.ram.wf32(s0 + 0x38, z);
        self.ram.w32(s0 + 0x48, 0x1555);
        if (self.f_1ebc38() as i32 >> 16) & 1 != 0 {
            let v = self.ram.r32(s0 + 0x48) << 1;
            self.ram.w32(s0 + 0x48, v);
        }
        if (self.f_1ebc38() as i32 >> 16) & 1 != 0 {
            let v = self.ram.r32(s0 + 0x48).wrapping_neg();
            self.ram.w32(s0 + 0x48, v);
        }
    }

    /// 0x141c74: the fight camera's point of fighter a0 into a1 (default (0, -100, 0, 1)): its bone 3's position
    /// (in the air or in a special state, kept no higher than its floor +0x15c - 100) or its body point +0x180;
    /// y then set to the floor - 100. 1 when the fighter has a model.
    pub(crate) fn f_141c74(&mut self, a0: u32, a1: u32) -> u32 {
        self.ram.w32(a1, 0);
        self.ram.wf32(a1 + 4, -100.0);
        self.ram.w32(a1 + 8, 0);
        self.ram.wf32(a1 + 0xc, 1.0);
        if a0 == 0 || self.ram.r32(a0 + 0x110) == 0 {
            return 0;
        }
        let floor = |m: &Self| m.ram.rf32(a0 + 0x15c) as f64 + -100.0;
        let y = floor(self) as f32;
        self.ram.wf32(a1 + 4, y);
        let model = self.ram.r32(a0 + 0x110);
        let i = self.f_16e40c(model, 3);
        let model = self.ram.r32(a0 + 0x110);
        let bone = (i << 6).wrapping_add(self.ram.r32(model + 0x1c)).wrapping_add(0x30);
        let p = self.quad(bone);
        if self.ram.r32(a0 + 0x128) & 0x4010_0000 != 0 || self.ram.r32(a0 + 0x12c) & 0x40000 != 0 {
            self.set_quad(a1, p);
            let y = self.ram.rf32(a1 + 4) as f64;
            if y.partial_cmp(&floor(self)) != Some(std::cmp::Ordering::Greater) {
                return 1;
            }
        } else {
            self.quad_copy(a1, a0 + 0x180);
        }
        let y = floor(self) as f32;
        self.ram.wf32(a1 + 4, y);
        1
    }

    /// 0x141e34: the fight camera a0 following its two fighters (+0x84, +0x88): the look-at point between them
    /// (+0xc0, weighted by who is in a special state), the side direction +0xa0 (flipping flag 0x40 when it turns
    /// over), the turn of a throw's shake, the distance from their spacing and heights, the eye +0xb0 and the
    /// heights eased toward the floor by +0x38 / +0x3c.
    pub(crate) fn f_141e34(&mut self, a0: u32) {
        let s2 = a0;
        let fr = FRAME_141E34;
        let f24 = self.f_145984();
        let (s0, s1) = (self.ram.r32(s2 + 0x84), self.ram.r32(s2 + 0x88));
        self.f_141a5c(s2, s0, s1);
        let r0 = self.f_141c74(s0, fr);
        let r1 = self.f_141c74(s1, fr + 0x10);
        if r0 == 0 && r1 == 0 {
            return;
        }
        // (engine: a 4-fighter fight framed whole, `multi`)
        self.multi_camera_points(fr);
        if f24 < self.ram.rf32(fr + 4) {
            self.ram.wf32(fr + 4, f24);
        }
        if f24 < self.ram.rf32(fr + 0x14) {
            self.ram.wf32(fr + 0x14, f24);
        }
        let flags = self.ram.r32(s2);
        let w = if flags & 0x200 != 0 {
            self.ram.rf32(0x0020_bfdc)
        } else if flags & 0x20000 != 0 {
            self.ram.rf32(0x0020_bfe0)
        } else if flags & 0x400 != 0 {
            self.ram.rf32(0x0020_bfe4)
        } else if flags & 0x40000 != 0 {
            self.ram.rf32(0x0020_bfe8)
        } else {
            0.5
        };
        let p0 = self.quad(fr);
        let p1 = self.quad(fr + 0x10);
        let mid = blend4(p0, p1, w);
        self.set_quad(s2 + 0xc0, mid);
        let down = [0.0f32, -1.0, 0.0, 1.0];
        let mut d = sub4(p0, p1);
        d[1] = 0.0;
        let mut f22 = len3(d);
        let (y0, y1) = (p0[1], p1[1]);
        let mut f23 = if y0 < y1 { y0 - f24 } else { y1 - f24 };
        let mut f20 = y0 - y1;
        f23 = -f23;
        if f20 < 0.0 {
            f20 = -f20;
        }
        if self.ram.r32(s2) & 0x60000 != 0 {
            if 300.0 < f22 {
                f22 = 300.0;
            }
            if 300.0 < f20 {
                f20 = 300.0;
            }
        }
        let side = if (f22 as f64) < 50.0 || self.ram.r32(s2) & 0x100 != 0 {
            let _ = norm3(sub4(p0, p1));
            self.quad(s2 + 0xa0)
        } else {
            let n = norm3(sub4(p0, p1));
            let c = [down[1] * n[2] - n[1] * down[2], down[2] * n[0] - n[2] * down[0], down[0] * n[1] - n[0] * down[1], 0.0];
            let c = norm3(c);
            let a = self.quad(s2 + 0xa0);
            let dot = a[0] * c[0] + a[1] * c[1] + a[2] * c[2];
            if dot < self.ram.rf32(0x0020_bfec) {
                let f = self.ram.r32(s2);
                self.ram.w32(s2, f ^ 0x40);
            }
            c
        };
        self.set_quad(s2 + 0xa0, side);
        let mut v = side;
        if self.ram.r32(s2) & 0x40 != 0 {
            v = scale4(v, -1.0);
        }
        let mut ang = self.ram.r32(s2 + 0x48) as i32;
        let f = self.ram.r32(s2);
        if f & 0x200 != 0 {
            ang = if f & 0x800 != 0 { 0x5555 } else { 0x2aaa };
        }
        let f = self.ram.r32(s2);
        if f & 0x400 != 0 {
            ang = if f & 0x800 != 0 { -0x5555 } else { -0x2aaa };
        }
        if ang != 0 {
            let i = ang.wrapping_add(2) >> 2;
            let table = self.ram.r32(SINE_TABLE);
            let c = self.ram.rf32(table + ((i.wrapping_add(0x1000) & 0x3fff) as u32) * 4);
            let s = self.ram.rf32(table + ((i & 0x3fff) as u32) * 4);
            let m = [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]];
            v = mat_vec(m, v);
        }
        let mut f21 = f22;
        if self.ram.r16(PAUSE) == 0 {
            let turn = self.ram.r32(s2 + 0x4c);
            if turn != 0 {
                let a = self.ram.r32(s2 + 0x48).wrapping_add(turn);
                self.ram.w32(s2 + 0x48, a);
            }
        }
        if (f21 as f64) < 200.0 {
            f21 = 200.0;
        }
        let f0 = f20 + 80.0;
        if f21 < f0 {
            f21 = f0;
        }
        if 150.0 < f23 && (f22 as f64) < 400.0 {
            f21 *= self.ram.rf32(0x0020_bff0);
        }
        f22 = f21;
        let k0 = f64::from_bits(self.ram.r64(0x001f_efd0));
        let k1 = f64::from_bits(self.ram.r64(0x001f_efd8));
        let mut f20 = ((k0 - f21 as f64) * k1) as f32;
        if f20 < 1.0 {
            f20 = 1.0;
        }
        f21 *= f20;
        f21 *= self.ram.rf32(s2 + 0x30);
        if self.ram.r32(s2) & 0x600 != 0 {
            f21 *= self.ram.rf32(s2 + 0x34);
        }
        let v = scale4(v, f21);
        let eye = add4(v, mid);
        self.set_quad(s2 + 0xb0, eye);
        if (f22 as f64) > 200.0 {
            let k2 = f64::from_bits(self.ram.r64(0x001f_efe0));
            let k3 = f64::from_bits(self.ram.r64(0x001f_efe8));
            let mut a = ((f22 as f64 - 200.0) * k2) as f32;
            let mut b = ((f22 as f64 - 200.0) * k3) as f32;
            if self.ram.r32(s2) & 0x600 != 0 {
                a = (a as f64 * 0.5) as f32;
                b = (b as f64 * 0.5) as f32;
            }
            let y = self.ram.rf32(s2 + 0xb4) - a;
            self.ram.wf32(s2 + 0xb4, y);
            let y = self.ram.rf32(s2 + 0xc4) - b;
            self.ram.wf32(s2 + 0xc4, y);
        }
        let y = f24 + (self.ram.rf32(s2 + 0xb4) - f24) * self.ram.rf32(s2 + 0x38);
        self.ram.wf32(s2 + 0xb4, y);
        let y = f24 + (self.ram.rf32(s2 + 0xc4) - f24) * self.ram.rf32(s2 + 0x3c);
        self.ram.wf32(s2 + 0xc4, y);
    }
}
