//! The PS2 game's code ported by address (engine addition, `prog`): the functions the script ops 09, 0b, 0c, 0d,
//! 13, 15, 17, 1b, 1c, 1d, 1e, 21 and 2a (`ops_more`) call that the port had none of, and their callees.
//!
//! Functions here that hand the address of a stack buffer to another function keep that buffer in the game's RAM, on
//! the stack of the stack buffers (`frame_enter` / `frame_leave`, as `b13b` does) near the top of RAM.
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::needless_return, clippy::too_many_arguments)]

use super::super::ram::Ram;
use super::super::Machine;

/// The word holding the stack pointer of the stack buffers (0: not used yet, the stack starts at `STACK_TOP`).
const STACK_PTR: u32 = 0x01ff_fff0;
/// The top of the stack buffers (the program's stack is the last MiB of RAM).
const STACK_TOP: u32 = 0x01ff_f000;

/// A stack frame of `n` bytes (16-byte aligned): its address.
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

// ---- shared: the C library and the file system the ops' debug output uses

impl Machine {
    /// 0x1ea818: __fixunssfsi, the float f12 as an unsigned integer: 0 for a NaN, a zero or a negative value,
    /// 0xffffffff for an infinity or a value of 2^32 or more, else truncated toward zero (the program unpacks the
    /// float with 0x1e9e88 and shifts its fraction; Rust's saturating cast gives the same for every input).
    pub(crate) fn f_1ea818(&mut self, f12: f32) -> u32 {
        f12 as u32
    }

    /// 0x1ec4d8: strlen (the string at a0).
    pub(crate) fn f_1ec4d8(&mut self, a0: u32) -> u32 {
        let mut p = a0;
        while self.ram.r8(p) != 0 {
            p = p.wrapping_add(1);
        }
        p.wrapping_sub(a0)
    }

    /// 0x14a080: a script's debug output: the string a1 written to the script's log file (its VM block's 0x30, the
    /// file's handle + 1, op 15) with 0x1d5c08 when one is open, else printed (0x10feb0 on the debug screen when the
    /// VM's flags (+8) have bit 2, else printf).
    pub(crate) fn f_14a080(&mut self, a0: u32, a1: u32) {
        let v = self.ram.r32(a0 + 0x10);
        let fd = self.ram.ri32(v + 0x30);
        if fd < 1 {
            if self.ram.r32(v + 8) & 4 == 0 {
                self.f_1ebbd8(a1);
            } else {
                self.f_10feb0(a1);
            }
        } else {
            let n = self.f_1ec4d8(a1);
            self.f_1d5c08((fd - 1) as u32, a1, n);
        }
    }

    /// 0x1d5388: the IOP file request table's entry of the handle a0 (0x215950 + a0 * 0x10, 16 of them), 0 when out
    /// of range.
    pub(crate) fn f_1d5388(&mut self, a0: u32) -> u32 {
        if a0 < 0x10 {
            a0 * 0x10 + 0x0021_5950
        } else {
            0
        }
    }

    /// 0x1d4340: the data cache written back over a1 bytes at a0 (the `cache 0x18` lines): nothing in the engine.
    pub(crate) fn f_1d4340(&mut self, a0: u32, a1: u32) {
        let _ = (a0, a1);
    }
}

// ---- ops 09, 0b, 0c, 0d, 13, 15, 17, 1b: their functions

/// The game's memory pool.
const POOL: u32 = 0x001f_4e78;
/// The pause controller's state (0x1f4058 .. 0x1f4067): +0 the state (i16, the result), +2 the pause counter, +4 the
/// mask, +6 the delay, +8 the mode's function, +0xc the mode's data.
const PAUSE: u32 = 0x001f_4058;

impl Machine {
    /// 0x1eb914: memcpy (a2 bytes from a1 to a0, forward: 32-byte steps of two 16-byte moves when both are 16-byte
    /// aligned, then 8-byte steps, then bytes): a0.
    pub(crate) fn f_1eb914(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let (mut d, mut s, mut n) = (a0, a1, a2);
        if n >= 0x20 && (s | d) & 0xf == 0 {
            loop {
                n -= 0x20;
                let v: Vec<u8> = self.ram.slice(s, 16).to_vec();
                s += 0x10;
                self.ram.write(d, &v);
                d += 0x10;
                let v: Vec<u8> = self.ram.slice(s, 16).to_vec();
                s += 0x10;
                self.ram.write(d, &v);
                d += 0x10;
                if n < 0x20 {
                    break;
                }
            }
            while n >= 8 {
                let v = self.ram.r64(s);
                n -= 8;
                s += 8;
                self.ram.w64(d, v);
                d += 8;
            }
        }
        while n != 0 {
            n -= 1;
            let b = self.ram.r8(s);
            s = s.wrapping_add(1);
            self.ram.w8(d, b);
            d = d.wrapping_add(1);
        }
        a0
    }

    /// 0x12381c: the pool a0's largest free block's data size less 0x10 (its size less 0x20), 0 when none is free.
    pub(crate) fn f_12381c(&mut self, a0: u32) -> u32 {
        let mut a2 = 0u32;
        let start = a0 + 4;
        let mut a1 = start;
        let mut used = self.ram.r32(a1 + 0xc);
        loop {
            if used == 0 {
                let v1 = self.ram.r32(a1 + 8).wrapping_sub(0x20);
                if a2 < v1 {
                    a2 = v1;
                }
            }
            a1 = self.ram.r32(a1);
            if a1 == start {
                return a2;
            }
            used = self.ram.r32(a1 + 0xc);
        }
    }

    /// 0x123788: realloc: the block a1 of the pool a0 given back and a block of a2 bytes (rounded up to 16) taken, its
    /// data copied over when it moved (no block a1: just the new block): the new block.
    pub(crate) fn f_123788(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let s2 = a1 & 0x0fff_ffff;
        let s1 = a2.wrapping_add(0xf) & 0xffff_fff0;
        if s2 == 0 {
            return self.f_123544(a0, s1);
        }
        self.f_123424(a0, s2);
        let s0 = self.f_123544(a0, s1);
        if s2 != s0 {
            self.f_1eb914(s0, s2, s1);
        }
        s0
    }

    /// 0x123860: the pool a0's map printed (its size, every block with its links, size and state, the link and size
    /// errors, the largest free size, the counts of used and free blocks): only the walk, the printing is printf.
    pub(crate) fn f_123860(&mut self, a0: u32) {
        let (mut free, mut used) = (0u32, 0u32);
        self.f_1ebbd8(0x001f_d5d0);
        self.f_1ebbd8(0x001f_d5e8);
        self.f_1ebbd8(0x001f_d600);
        self.f_1ebbd8(0x001f_d630);
        let start = a0 + 4;
        let mut s0 = start;
        loop {
            self.f_1ebbd8(0x001f_d660);
            let st = self.ram.r32(s0 + 0xc);
            if st == 0 {
                free += 1;
            } else if st == 1 {
                used += 1;
            } else {
                self.f_1ebbd8(0x001f_d680);
            }
            if s0 == self.ram.r32(a0) {
                self.f_1ebbd8(0x0020_c4f0);
            }
            self.f_1ebbd8(0x0020_c4f8);
            let next = self.ram.r32(s0);
            if !(s0 == start || next == start || s0.wrapping_add(self.ram.r32(s0 + 8)) == next) {
                self.f_1ebbd8(0x001f_d6a0);
            }
            if self.ram.r32(self.ram.r32(s0) + 4) != s0 {
                self.f_1ebbd8(0x001f_d6d8);
            }
            s0 = self.ram.r32(s0);
            if s0 == start {
                break;
            }
        }
        self.f_12381c(a0);
        self.f_12381c(a0);
        self.f_1ebbd8(0x001f_d710);
        let _ = (free, used);
        self.f_1ebbd8(0x001f_d728);
    }

    /// 0x123d40: the pool block a1 saved to the file named a2 (0x119eec, its data size from its header): the bytes
    /// written. A null block: nothing (the program then gives back its caller's v0; 0 here, the caller deals with it).
    pub(crate) fn f_123d40(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = a0;
        if a1 == 0 {
            return 0;
        }
        let b = a1 & 0x0fff_ffff;
        let n = self.ram.r32(b.wrapping_sub(8)).wrapping_sub(0x10);
        self.f_119eec(a2, b, n)
    }

    /// 0x119eec: a2 bytes at a1 saved to the file "host0:" + the name a0 (opened 0x602, sought to 0, written,
    /// closed; a fatal error when it cannot be made): what the write gave.
    pub(crate) fn f_119eec(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let len = self.f_1ec4d8(a0);
        let n = ((len.wrapping_add(7) << 3) >> 3).wrapping_add(0xf) >> 4 << 4;
        let sp = frame_enter(&mut self.ram, n.max(0x10));
        self.ram.w32(sp, self.ram.r32(0x0020_c438));
        self.ram.w16(sp + 4, self.ram.r16(0x0020_c43c));
        self.ram.w8(sp + 6, self.ram.r8(0x0020_c43e));
        self.f_1ebfc4(sp, a0);
        self.f_1ebbd8(0x001f_c4b0);
        let fd = self.f_1d55c0(sp, 0x602, 0, 0, 0, 0, 0, 0);
        if (fd as i32) < 0 {
            self.f_11fac8();
        }
        self.f_1d5878(fd, 0, 0);
        let r = self.f_1d5c08(fd, a1, a2);
        self.f_1d5780(fd);
        self.f_1ebbd8(0x0020_c440);
        frame_leave(&mut self.ram, sp, n.max(0x10));
        r
    }

    /// 0x1d5780: the file system's close of the handle a0 through the IOP's file server (0x1d4c50, function 1, the
    /// request at 0x214c40 with the IOP's handle; the entry freed): the IOP's answer (0x215880), or -1 no server or
    /// the call failed, -0x10 busy, -9 a bad handle.
    pub(crate) fn f_1d5780(&mut self, a0: u32) -> u32 {
        let s3 = 0x0021_4c40;
        let s0 = self.f_1d5388(a0);
        if self.ram.r32(0x001f_9314) == 0 {
            return (-1i32) as u32;
        }
        if self.f_1d53c0() != 0 {
            return (-0x10i32) as u32;
        }
        if s0 == 0 || self.ram.r32(s0 + 4) == 0 {
            self.f_1d53c8();
            return (-9i32) as u32;
        }
        self.ram.w32(s3, self.ram.r32(s0));
        let s1 = 0x0021_5880;
        if (self.f_1d4c50(0x0021_5a50, 1, 0, s3, 4, s1, 4, 0) as i32) < 0 {
            self.f_1d53c8();
            return (-1i32) as u32;
        }
        self.ram.w32(s0 + 4, 0);
        let r = self.ram.r32(s1 | 0x2000_0000);
        self.f_1d53c8();
        r
    }

    /// 0x1d5878: the file system's lseek of the handle a0 to a1 from a2 (0 start, 1 current, 2 end) through the
    /// IOP's file server (0x1d4c50, function 4, the request at 0x214c40): the new position (0x215880), 0 for a
    /// no-wait file, or -1 / -0x10 / -9 as 0x1d5780.
    pub(crate) fn f_1d5878(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let s1 = 0x0021_4c40;
        let s0 = self.f_1d5388(a0);
        if self.ram.r32(0x001f_9314) == 0 {
            return (-1i32) as u32;
        }
        if self.f_1d53c0() != 0 {
            return (-0x10i32) as u32;
        }
        if s0 == 0 || self.ram.r32(s0 + 4) == 0 {
            self.f_1d53c8();
            return (-9i32) as u32;
        }
        let v0 = self.ram.r32(s0);
        self.ram.w32(s1 + 4, a1);
        self.ram.w32(s1, v0);
        self.ram.w32(s1 + 8, a2);
        let mut s6 = 0;
        if self.ram.r32(s0 + 4) & 0x8000 != 0 {
            s6 = 1;
        }
        let s2 = 0x0021_5880;
        if (self.f_1d4c50(0x0021_5a50, 4, s6, s1, 0xc, s2, 4, 0x001d_53d0) as i32) < 0 {
            self.f_1d53c8();
            return (-1i32) as u32;
        }
        if self.ram.r32(s0 + 4) & 0x8000 != 0 {
            return 0;
        }
        let r = self.ram.r32(s2 | 0x2000_0000);
        self.f_1d53c8();
        r
    }

    /// 0x11cfe4: the pause controller reset and its mode a0 chosen: 1 the debug menu (0x1bbb2c), 2 / 3 the pause
    /// menus (0x148548 / 0x148ad0), else none; a negative mode masks the pause (+4 = -1).
    pub(crate) fn f_11cfe4(&mut self, a0: u32) {
        let v1 = PAUSE;
        self.ram.w16(v1, 0);
        self.ram.w16(v1 + 2, 0);
        self.ram.w16(v1 + 4, 0);
        self.ram.w32(v1 + 8, 0);
        self.ram.w32(v1 + 0xc, 0);
        self.ram.w16(v1 + 6, 0);
        let a = a0 as i32;
        if a < 0 {
            self.ram.w16(v1 + 4, 0xffff);
        }
        match a {
            1 => {
                self.f_1bbb2c();
            }
            2 => {
                self.f_148548();
            }
            3 => {
                self.f_148ad0();
            }
            _ => {}
        }
    }

    /// 0x11d07c: the pause controller's mode data (0x1f4064) given back to the pool, cleared.
    pub(crate) fn f_11d07c(&mut self) {
        let a1 = self.ram.r32(PAUSE + 0xc);
        if a1 != 0 {
            self.f_123424(POOL, a1);
        }
        self.ram.w32(PAUSE + 0xc, 0);
    }

    /// 0x11d0b4: the pause controller stepped with the pad record a0: masked (+4 negative): 0; a delay (+6)
    /// counting down: 1 until it ends; in a fight (0x1f4bc8): the mode's function (+8, with its data +0xc and the
    /// pad) when there is one, else the plain pause: START pauses (a sound, the music halved), START again resumes
    /// (counter -4), SELECT quits (-1); the state 0xf while paused, the counter xor the mask otherwise (sign-extended).
    pub(crate) fn f_11d0b4(&mut self, a0: u32) -> u32 {
        let s1 = a0;
        let st = |m: &Self| m.ram.ri16(PAUSE) as i32 as u32;
        if self.ram.ri16(PAUSE + 4) < 0 {
            self.ram.w16(PAUSE, 0);
            return 0;
        }
        if self.ram.ri16(PAUSE + 6) != 0 {
            let v = self.ram.r16(PAUSE + 6).wrapping_sub(1);
            self.ram.w16(PAUSE + 6, v);
            self.ram.w16(PAUSE, if v != 0 { 1 } else { 0 });
            return st(self);
        }
        if self.ram.ri16(0x001f_4bc8) == 0 {
            return st(self);
        }
        let f = self.ram.r32(PAUSE + 8);
        if f != 0 {
            let d = self.ram.r32(PAUSE + 0xc);
            return match self.prog_call(f, [d, s1, 0, 0, 0, 0, 0, 0], [0.0; 8]) {
                Some(v) => v,
                None => {
                    self.not_ported(f);
                    0
                }
            };
        }
        let s0 = PAUSE;
        if self.ram.ri16(s0 + 2) == 0 {
            if self.ram.r16(s1 + 0xc) & 0x800 != 0 {
                self.f_1c5128(0x300, 2);
                self.ram.w16(s0 + 2, 0xf);
                self.ram.w16(s0 + 4, 0);
                let v = self.ram.ri16(0x001f_4bbc) as i32;
                self.f_1c4754((v / 2) as u32);
            }
        } else if self.ram.ri16(s0 + 2) > 0 {
            self.ram.w16(s0 + 4, 0);
            if self.ram.r16(s1 + 0xa) & 0xf == 0 {
                self.f_10feb0(0x0020_c448);
            }
            if self.ram.r16(s1 + 0xc) & 0x100 != 0 {
                self.f_1c5128(0x300, 6);
                self.f_1c4754((-1i32) as u32);
                return (-1i32) as u32;
            }
            if self.ram.r16(s1 + 0xc) & 0x800 != 0 {
                self.f_1c5128(0x300, 4);
                self.ram.w16(s0 + 2, 0xfffc);
                self.ram.w16(s0 + 4, 0);
                self.ram.w16(PAUSE, 0xf);
                self.f_1c4754((-1i32) as u32);
                return st(self);
            }
            if self.ram.ri16(0x001f_4b70) != 0 && self.ram.r16(s1 + 0x10) & 1 != 0 {
                self.ram.w16(s0 + 4, 0xf);
            }
        } else {
            if self.ram.ri16(s0 + 2) < 0 {
                let v = self.ram.r16(s0 + 2).wrapping_add(1);
                self.ram.w16(s0 + 2, v);
            }
            self.ram.w16(PAUSE, 0xf);
            return st(self);
        }
        let v = self.ram.r16(s0 + 2) ^ self.ram.r16(s0 + 4);
        self.ram.w16(PAUSE, v);
        st(self)
    }

    /// 0x148548: the pause controller's mode 2 (the pause menu 0x14858c, 0x28 bytes of data, its +0x18 0).
    pub(crate) fn f_148548(&mut self) -> u32 {
        let d = self.f_123544(POOL, 0x28);
        self.ram.w32(PAUSE + 0xc, d);
        self.ram.w32(PAUSE + 8, 0x0014_858c);
        self.ram.w32(d + 0x18, 0);
        0
    }

    /// 0x148ad0: the pause controller's mode 3 (the pause menu 0x148b48, 0x38 bytes of data, its +0x18 0, its
    /// cursor reset with 0x148b1c).
    pub(crate) fn f_148ad0(&mut self) -> u32 {
        let d = self.f_123544(POOL, 0x38);
        self.ram.w32(PAUSE + 8, 0x0014_8b48);
        self.ram.w32(PAUSE + 0xc, d);
        self.ram.w32(d + 0x18, 0);
        self.f_148b1c(d);
        0
    }

    /// 0x148b1c: the pause menu's (0x148b48) items at a0 + 0x24 .. 0x35 reset (0, 1, 0, 1, then 0s).
    pub(crate) fn f_148b1c(&mut self, a0: u32) {
        for (o, v) in [(0x24, 0), (0x26, 1), (0x28, 0), (0x2a, 1), (0x2c, 0), (0x2e, 0), (0x30, 0), (0x32, 0), (0x34, 0)] {
            self.ram.w16(a0 + o, v);
        }
    }

    /// 0x1bbb2c: the pause controller's mode 1 (the debug menu 0x1bbb70, 0x20 bytes of data, its +0x18 0).
    pub(crate) fn f_1bbb2c(&mut self) -> u32 {
        let d = self.f_123544(POOL, 0x20);
        self.ram.w32(PAUSE + 0xc, d);
        self.ram.w32(PAUSE + 8, 0x001b_bb70);
        self.ram.w32(d + 0x18, 0);
        0
    }

    /// 0x1c4754: the music's volume set to a0 (a negative a0: the configured volume, the i16 at 0x1f4bbc) as
    /// a0 * 90 / 100 * 127 / 100 (the sound RPC 0x405).
    pub(crate) fn f_1c4754(&mut self, a0: u32) {
        let mut a = a0 as i32;
        if a < 0 {
            a = self.ram.ri16(0x001f_4bbc) as i32;
        }
        let v1 = a.wrapping_mul(0x5a) / 100;
        let a3 = ((v1 << 7).wrapping_sub(v1)) / 100;
        self.f_1c9040(0, 0, 0x405, a3 as i64 as u64, 0, 0, 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    }

    /// 0x154bdc: a trail effect task (0x1a9978, priority 0x19, 0x40 bytes) for the fighter a0 between the joints a1
    /// and a2 (mapped through the form's joint table when in range) from frame t0 to a3 (t0 at most 0xf0, a3 not
    /// before it), t1 its kind, t2 its colour; with t3 not when the fighter's state (+0x12 / 16) is 3.
    pub(crate) fn f_154bdc(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32, a6: u32, a7: u32) {
        let (s3, mut s2, mut s4, s5, s1, s6, s7) = (a0, a1, a2, a3, a4, a5, a6);
        if s3 == 0 || s1 >= 0xf1 {
            return;
        }
        if (s5.wrapping_sub(s1) as i32) < 0 || (s6 as i32) < 0 {
            return;
        }
        if a7 != 0 {
            let v1 = self.ram.ri16(s3 + 0x12) as i32;
            let v = if v1 < 0 { v1 + 0xf } else { v1 };
            if v >> 4 == 3 {
                return;
            }
        }
        let s0 = self.f_1248ac(0x19, 0x001a_9978, 0x40);
        if s0 == 0 {
            return;
        }
        let v1 = self.ram.r32(s3 + 0x114);
        let t = if self.ram.r32(v1) & 4 == 0 { self.ram.r32(v1 + 0x28) } else { self.ram.r32(v1 + 0x2c) };
        if (s2 as i32) < self.ram.ri16(t) as i32 {
            s2 = self.ram.ri16(t + 2 + 2 * s2) as i32 as u32;
        }
        if (s4 as i32) < self.ram.ri16(t) as i32 {
            s4 = self.ram.ri16(t + 2 + 2 * s4) as i32 as u32;
        }
        self.ram.w32(s0 + 8, s1);
        self.ram.w32(s0 + 0xc, s5.wrapping_sub(s1));
        self.ram.w32(s0 + 0x10, s6);
        self.ram.w32(s0, 0);
        let obj = self.ram.r32(s3 + 0x110);
        self.ram.w32(s0 + 0x14, obj);
        let j = self.f_16e40c(obj, s2);
        self.ram.w32(s0 + 0x18, j);
        let j = self.f_16e40c(self.ram.r32(s0 + 0x14), s4);
        self.ram.w32(s0 + 0x1c, j);
        for o in [0x20, 0x24, 0x28, 0x30, 0x34, 0x38] {
            self.ram.w32(s0 + o, 0);
        }
        self.ram.w32(s0 + 0x3c, s7);
    }

    /// 0x17b240: the direction of the vector a0 seen from above (x, -z by 0x120c5c) in degrees.
    pub(crate) fn f_17b240(&mut self, a0: u32) -> f32 {
        let (x, z) = (self.ram.rf32(a0), self.ram.rf32(a0 + 8));
        let v = self.f_120c5c(x, -z);
        v as i32 as f32 * 0.005_493_164
    }
}

// ---- op 13: the pause controller's modes (0x14858c, 0x148b48, 0x1bbb70) and their callees

/// The small-data word op 13's practice menu keeps its "character select" task in (gp - 0x5f78).
const PRACTICE_TASK: u32 = 0x0020_df78;

impl Machine {
    /// A call through a function pointer of the program (a menu's item function, a mode): its v0, 0 (counted as
    /// not ported) when the address is no ported function.
    fn pause_call(&mut self, addr: u32, a: [u32; 8], f: [f32; 8]) -> u32 {
        match self.prog_call(addr, a, f) {
            Some(v) => v,
            None => {
                self.not_ported(addr);
                0
            }
        }
    }

    /// The pause state word (0x1f4058) sign-extended: what the modes give back.
    fn pause_state(&self) -> u32 {
        self.ram.ri16(PAUSE) as i32 as u32
    }

    /// The pause modes' end (states 0xf0 / 0xf1): state 0xff, the chosen item (+0x20, or +0x1c for the debug
    /// menu) into the fight flow's 0x1f4224, the mode cleared, its data given back: -1.
    fn pause_end(&mut self, a0: u32, pick: u32) -> u32 {
        self.ram.w32(a0 + 0x18, 0xff);
        self.ram.w32(0x001f_4224, self.ram.r32(a0 + pick));
        self.ram.w32(PAUSE + 8, 0);
        self.ram.w32(PAUSE + 0xc, 0);
        self.f_123424(POOL, a0);
        (-1i32) as u32
    }

    /// 0x124138: a menu at a0 made: +0 (u16) 0, +2..+5 0, +8 its item function a1, +6 its item count a2, +7 the
    /// cursor 1, +0x10 / +0x12 the halves a3 / t0, +0x14 0 (the pad: none, 0x1f4d30).
    pub(crate) fn f_124138(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) {
        self.ram.w16(a0, 0);
        self.ram.w8(a0 + 2, 0);
        self.ram.w8(a0 + 3, 0);
        self.ram.w8(a0 + 4, 0);
        self.ram.w8(a0 + 5, 0);
        self.ram.w32(a0 + 8, a1);
        self.ram.w8(a0 + 6, a2 as u8);
        self.ram.w8(a0 + 7, 1);
        self.ram.w16(a0 + 0x10, a3 as u16);
        self.ram.w16(a0 + 0x12, a4 as u16);
        self.ram.w32(a0 + 0x14, 0);
    }

    /// 0x12416c: the menu a0 stepped: state +2 0 becomes 1; in state 1, unless locked (+3), the cursor moved by the
    /// pad (0x124284) and the item function called with the cursor; then drawn (0x1241e4).
    pub(crate) fn f_12416c(&mut self, a0: u32) {
        let st = self.ram.r8(a0 + 2);
        if st != 1 {
            if st != 0 {
                return;
            }
            self.ram.w8(a0 + 2, st.wrapping_add(1));
        }
        if self.ram.r8(a0 + 3) == 0 {
            self.f_124284(a0);
            let f = self.ram.r32(a0 + 8);
            let c = self.ram.r8(a0 + 7) as u32;
            self.pause_call(f, [a0, c, 0, 0, 0, 0, 0, 0], [0.0; 8]);
        }
        self.f_1241e4(a0);
    }

    /// 0x1241e4: the menu a0 drawn by its item function: 0x100 (the frame), 0x100 + k for each item k (the cursor's
    /// marker 0x1243d4 or the others' 0x124400 first), 0x1ff (the end).
    pub(crate) fn f_1241e4(&mut self, a0: u32) {
        let f = self.ram.r32(a0 + 8);
        self.pause_call(f, [a0, 0x100, 0, 0, 0, 0, 0, 0], [0.0; 8]);
        let mut k: u32 = 1;
        if self.ram.r8(a0 + 6) != 0 {
            loop {
                if k == self.ram.r8(a0 + 7) as u32 {
                    self.f_1243d4(a0);
                } else {
                    self.f_124400(a0);
                }
                let f = self.ram.r32(a0 + 8);
                self.pause_call(f, [a0, (k + 0x100) & 0xffff, 0, 0, 0, 0, 0, 0], [0.0; 8]);
                k += 1;
                if (self.ram.r8(a0 + 6) as i32) < k as i32 {
                    break;
                }
            }
        }
        let f = self.ram.r32(a0 + 8);
        self.pause_call(f, [a0, 0x1ff, 0, 0, 0, 0, 0, 0], [0.0; 8]);
    }

    /// 0x124284: the menu a0's cursor (+7, 1 .. +6, wrapping) moved by its pad record (+0x14, else 0x1f4d30) when
    /// no button of +0xa's low 12 bits is held: vertical menus (+5 0) down 0x4000 / up 0x1000, horizontal ones
    /// right 0x2000 / left 0x8000 (of +0x10), each with its sound.
    pub(crate) fn f_124284(&mut self, a0: u32) {
        let mut p = 0x001f_4d30;
        let q = self.ram.r32(a0 + 0x14);
        if q != 0 {
            p = q;
        }
        if self.ram.r16(p + 0xa) & 0xfff != 0 {
            return;
        }
        let (next, prev, snd) = if self.ram.r8(a0 + 5) == 0 { (0x4000, 0x1000, 10) } else { (0x2000, 0x8000, 0xb) };
        if self.ram.r16(p + 0x10) & next != 0 {
            self.f_1c5128(0x300, snd);
            let c = self.ram.r8(a0 + 7);
            self.ram.w8(a0 + 7, if c < self.ram.r8(a0 + 6) { c + 1 } else { 1 });
        }
        if self.ram.r16(p + 0x10) & prev == 0 {
            return;
        }
        self.f_1c5128(0x300, snd);
        let c = self.ram.r8(a0 + 7);
        let v = if c == 1 { self.ram.r8(a0 + 6) } else { c.wrapping_sub(1) };
        self.ram.w8(a0 + 7, v);
    }

    /// 0x1243d4: the cursor's marker printed on the debug screen unless the menu hides it (+4).
    pub(crate) fn f_1243d4(&mut self, a0: u32) {
        if self.ram.r8(a0 + 4) == 0 {
            self.f_10feb0(0x0020_c500);
        }
    }

    /// 0x124400: the other items' marker printed on the debug screen unless the menu hides it (+4).
    pub(crate) fn f_124400(&mut self, a0: u32) {
        if self.ram.r8(a0 + 4) == 0 {
            self.f_10feb0(0x0020_c508);
        }
    }

    /// 0x12c8f0: the screen fade's request: 0x1f4270 a0, 0x1f4274 0, 0x1f4278 a1.
    pub(crate) fn f_12c8f0(&mut self, a0: u32, a1: u32) {
        self.ram.w32(0x001f_4270, a0);
        self.ram.w32(0x001f_4274, 0);
        self.ram.w32(0x001f_4278, a1);
    }

    /// 0x147ed0: the controller configuration screen started for the menu a0 (a task, priority 0x1f, update
    /// 0x1ac000, 0xc bytes: +0 0, +8 a0).
    pub(crate) fn f_147ed0(&mut self, a0: u32) {
        let p = self.f_1248ac(0x1f, 0x001a_c000, 0xc);
        self.ram.w32(p, 0);
        self.ram.w32(p + 8, a0);
    }

    /// 0x147f0c: the quit confirmation started for the menu a0 with the pad a1 (a task, priority 0x1f, update
    /// 0x147f5c, 0x14 bytes: +0 0, +8 a0, +0xc a1): 0.
    pub(crate) fn f_147f0c(&mut self, a0: u32, a1: u32) -> u32 {
        let p = self.f_1248ac(0x1f, 0x0014_7f5c, 0x14);
        self.ram.w32(p, 0);
        self.ram.w32(p + 0xc, a1);
        self.ram.w32(p + 8, a0);
        0
    }

    /// 0x1249c8: a task of priority a0 running a1 with a2 bytes of data, its block from the top of the pool
    /// (0x1236a4), linked in at the end of its bucket (before the sentinel a0 + 1 of 0x1f4e90): its data, 0 when
    /// the pool is full.
    pub(crate) fn f_1249c8(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let b = self.f_1236a4(POOL, a2.wrapping_add(0x10));
        if b == 0 {
            return 0;
        }
        let k = (a0 as i32).wrapping_add(1);
        let q = if k > -1 { k } else { a0 as i32 + 0x20 };
        let k = k - ((q >> 5) << 5);
        let s = ((k << 4) as u32).wrapping_add(0x001f_4e90);
        let v0 = self.ram.r32(s + 4);
        let v1 = self.ram.r32(v0);
        self.ram.w32(b, v1);
        self.ram.w32(b + 4, v0);
        self.ram.w32(v1 + 4, b);
        self.ram.w32(v0, b);
        self.ram.w32(b + 8, a1);
        self.ram.w32(b + 0xc, 0);
        b + 0x10
    }

    /// 0x1b87e0: the character select started from the practice menu (a task at the pool's top, priority 0x1d,
    /// update 0x1b881c, 4 bytes... the program writes +0 0 and +4 a0): its data.
    pub(crate) fn f_1b87e0(&mut self, a0: u32) -> u32 {
        let p = self.f_1249c8(0x1d, 0x001b_881c, 4);
        self.ram.w32(p, 0);
        self.ram.w32(p + 4, a0);
        p
    }

    /// 0x123dcc: a record pool of a1 records of a2 bytes from the pool a0 (0x123e38 links them): its header.
    pub(crate) fn f_123dcc(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let n = ((a2.wrapping_add(0xf) & 0xffff_fff0).wrapping_add(4)).wrapping_mul(a1).wrapping_add(0x10);
        let p = self.f_123544(a0, n);
        self.f_123e38(p, a1, a2);
        p
    }

    /// 0x123e38: the record pool at a0 laid out: +0xc the record size (a2 rounded up to 16), +8 the count a1, +0 /
    /// +4 the first record (a0 + 0x10), each record's first word the next one (size + 4 apart), the last 0.
    pub(crate) fn f_123e38(&mut self, a0: u32, a1: u32, a2: u32) {
        let size = a2.wrapping_add(0xf) & 0xffff_fff0;
        self.ram.w32(a0 + 0xc, size);
        self.ram.w32(a0 + 8, a1);
        let mut p = a0 + 0x10;
        self.ram.w32(a0 + 4, p);
        self.ram.w32(a0, p);
        if a1 != 1 {
            let mut k = 0u32;
            loop {
                let q = p.wrapping_add(size).wrapping_add(4);
                self.ram.w32(p, q);
                p = q;
                k += 1;
                if k >= a1.wrapping_sub(1) {
                    break;
                }
            }
        }
        self.ram.w32(p, 0);
    }

    /// 0x125338: the tasks' list printed (0x125358 on the ring at 0x1f4e90).
    pub(crate) fn f_125338(&mut self) {
        self.f_125358(0x001f_4e90);
    }

    /// 0x125358: the task ring at a0 printed bucket by bucket (each bucket's count, the total): only the walk, the
    /// printing is printf.
    pub(crate) fn f_125358(&mut self, a0: u32) {
        self.f_1ebbd8(0x001f_d868);
        let mut p = a0;
        loop {
            self.f_1ebbd8(0x001f_d880);
            p = self.ram.r32(p);
            while self.ram.r32(p + 8) != 0 {
                self.f_1ebbd8(0x0020_c520);
                p = self.ram.r32(p);
            }
            self.f_1ebbd8(0x0020_c528);
            if p == a0 {
                break;
            }
        }
        self.f_1ebbd8(0x001f_d890);
        self.f_1ebbd8(0x0020_c530);
    }

    /// 0x1730f4: the model database printed (each model record of the list at *0x20f288 until the one whose first
    /// word is 1, its blocks' sizes by 0x123d74): only the walk, the printing is printf.
    pub(crate) fn f_1730f4(&mut self) {
        self.f_1ebbd8(0x0020_3110);
        let mut p = self.ram.r32(0x0020_f288);
        while self.ram.r32(p) != 1 {
            let r = self.ram.r32(p);
            self.f_1ebbd8(0x0020_3128);
            self.f_123d74(POOL, self.ram.r32(r + 0x1c));
            self.f_123d74(POOL, self.ram.r32(r + 0x20));
            self.f_1ebbd8(0x0020_3148);
            self.f_123d74(POOL, self.ram.r32(r + 0x24));
            self.f_123d74(POOL, self.ram.r32(r + 0x40));
            self.f_1ebbd8(0x0020_3168);
            p = self.ram.r32(p + 8);
        }
        self.f_1ebbd8(0x0020_3190);
    }

    /// The debug menu's tools (0x1bc058, 0x1bd234, 0x1be5ec, 0x1beb60, 0x1bf22c, 0x1bfed4): unless one with the
    /// update `upd` runs already (0x1251f0), a task of priority 0x1f with `n` bytes (0x124830), +0x18 0, +0xc the
    /// menu a0: 0, else -1.
    fn debug_tool(&mut self, a0: u32, upd: u32, n: u32) -> u32 {
        if self.f_1251f0(upd) != 0 {
            return (-1i32) as u32;
        }
        let p = self.f_124830(0x1f, upd, n);
        self.ram.w32(p + 0x18, 0);
        self.ram.w32(p + 0xc, a0);
        0
    }

    /// 0x1bc058: the debug menu's tool 2 (update 0x1bc0b0, 0x50 bytes).
    pub(crate) fn f_1bc058(&mut self, a0: u32) -> u32 {
        self.debug_tool(a0, 0x001b_c0b0, 0x50)
    }

    /// 0x1bd234: the debug menu's tool 4 (update 0x1bd28c, 0x74 bytes).
    pub(crate) fn f_1bd234(&mut self, a0: u32) -> u32 {
        self.debug_tool(a0, 0x001b_d28c, 0x74)
    }

    /// 0x1be5ec: the debug menu's tool 3 (update 0x1be644, 0x28 bytes).
    pub(crate) fn f_1be5ec(&mut self, a0: u32) -> u32 {
        self.debug_tool(a0, 0x001b_e644, 0x28)
    }

    /// 0x1beb60: the debug menu's tool 5 (update 0x1bebb8, 0x28 bytes).
    pub(crate) fn f_1beb60(&mut self, a0: u32) -> u32 {
        self.debug_tool(a0, 0x001b_ebb8, 0x28)
    }

    /// 0x1bf22c: the debug menu's tool 6 (update 0x1bf284, 0x40 bytes).
    pub(crate) fn f_1bf22c(&mut self, a0: u32) -> u32 {
        self.debug_tool(a0, 0x001b_f284, 0x40)
    }

    /// 0x1bfed4: the debug menu's tool 7 (update 0x1bff2c, 0x24 bytes).
    pub(crate) fn f_1bfed4(&mut self, a0: u32) -> u32 {
        self.debug_tool(a0, 0x001b_ff2c, 0x24)
    }

    /// 0x14858c: pause mode 2, the pause menu (data a0: a menu at +0, +0x18 its state, +0x1c a timer, +0x20 the
    /// choice, +0x24 the pad that paused) stepped with the pad a1: made (state 0, items by 0x148914), paused by
    /// START on either pad, the menu run (RESUME, CONTROLLER CONFIG 0x147ed0, QUIT 0x147f0c; 0x10 or START on
    /// RESUME resumes), the quit's fade (state 2, 10 frames), the end (0xf0 / 0xf1): the pause state.
    pub(crate) fn f_14858c(&mut self, a0: u32, a1: u32) -> u32 {
        let s0 = a0;
        let st = self.ram.ri32(s0 + 0x18);
        match st {
            2 => {
                let t = self.ram.ri32(s0 + 0x1c) + 1;
                self.ram.wi32(s0 + 0x1c, t);
                if t >= 0xb {
                    self.ram.w32(s0 + 0x18, 0xf0);
                }
                return self.pause_state();
            }
            0xf0 | 0xf1 => {
                if st == 0xf0 {
                    self.ram.w32(s0 + 0x18, 0xf1);
                }
                return self.pause_end(s0, 0x20);
            }
            0 => {
                self.ram.w32(s0 + 0x20, 0);
                self.f_124138(s0, 0x0014_8914, 3, (-1i32) as u32, (-1i32) as u32);
                self.ram.w8(s0 + 4, 0xff);
                self.ram.wi32(s0 + 0x18, self.ram.ri32(s0 + 0x18) + 1);
                return self.pause_state();
            }
            1 => {}
            _ => return self.pause_state(),
        }
        if self.ram.ri16(PAUSE + 2) == 0 {
            if self.ram.r16(a1 + 0xc) & 0x800 != 0 {
                if self.ram.r16(0x001f_4c3c) & 0x800 != 0 {
                    self.ram.w32(s0 + 0x24, 0x001f_4c30);
                }
                if self.ram.r16(0x001f_4c7c) & 0x800 != 0 {
                    self.ram.w32(s0 + 0x24, 0x001f_4c70);
                }
                self.ram.w32(s0 + 0x14, self.ram.r32(s0 + 0x24));
                self.f_1c5128(0x300, 2);
                self.ram.w16(PAUSE + 2, 0xf);
                self.ram.w16(PAUSE + 4, 0);
                self.ram.w8(s0 + 7, 1);
                self.ram.w8(s0 + 2, 0);
                self.f_1c4754(0);
            }
        } else if self.ram.ri16(PAUSE + 2) > 0 {
            self.ram.w16(PAUSE + 4, 0);
            let mut c = self.ram.r8(s0 + 2);
            if c == 0xf9 {
                self.ram.w8(s0 + 2, 0);
                if self.ram.r8(s0 + 7) == 3 && self.ram.r32(0x001f_4224) == 0 {
                    self.f_12c8f0((-1i32) as u32, 0xa);
                    self.f_1c4e64();
                    self.f_1c4754((-1i32) as u32);
                    self.ram.w32(s0 + 0x1c, 0);
                    self.ram.wi32(s0 + 0x18, self.ram.ri32(s0 + 0x18) + 1);
                    return self.pause_state();
                }
                c = self.ram.r8(s0 + 2);
            }
            if c == 0xf8 {
                return self.pause_state();
            }
            if self.ram.r16(self.ram.r32(s0 + 0x24) + 0xa) & 0xf == 0 {
                self.f_12416c(s0);
            }
            let pad = self.ram.r32(s0 + 0x24);
            let b = self.ram.r16(pad + 0xc);
            let resume = if b & 0x10 != 0 {
                true
            } else if self.ram.r8(s0 + 7) == 1 {
                b & 0x840 != 0
            } else {
                if self.ram.r16(self.ram.r32(s0 + 0x24) + 0xc) & 0x840 == 0 {
                    return self.pause_state();
                }
                self.ram.w8(s0 + 2, 0xf8);
                match self.ram.r8(s0 + 7) {
                    2 => {
                        self.f_1c5128(0x300, 9);
                        self.f_147ed0(s0);
                    }
                    3 => {
                        self.f_1c5128(0x300, 9);
                        let p = self.ram.r32(s0 + 0x24);
                        self.f_147f0c(s0, p);
                    }
                    _ => self.ram.w8(s0 + 2, 0),
                }
                false
            };
            if resume {
                self.f_1c5128(0x300, 4);
                self.ram.w16(PAUSE + 2, 0xfff6);
                self.ram.w16(PAUSE + 4, 0);
                self.ram.w16(PAUSE, 0xf);
                return self.pause_state();
            }
        } else {
            if self.ram.ri16(PAUSE + 2) < 0 {
                let v = self.ram.r16(PAUSE + 2).wrapping_add(1);
                self.ram.w16(PAUSE + 2, v);
            }
            if self.ram.ri16(PAUSE + 2) == 0 {
                self.f_1c4754((-1i32) as u32);
            }
            self.ram.w16(PAUSE, 0xf);
            return self.pause_state();
        }
        let v = self.ram.r16(PAUSE + 2) ^ self.ram.r16(PAUSE + 4);
        self.ram.w16(PAUSE, v);
        self.pause_state()
    }

    /// 0x148914: the pause menu's (0x14858c) item function: a1 0x100 the frame (a dark box, "PAUSED"), 0x101 ..
    /// 0x103 the items (RESUME, CONTROLLER CONFIG, QUIT; the cursor's one highlighted) as text (0x1ae8e0, scale
    /// 0.75), 0x1ff the end: 0, 1 for anything else but 1..3.
    pub(crate) fn f_148914(&mut self, a0: u32, a1: u32) -> u32 {
        let a1 = a1 & 0xffff;
        let mut col: u32 = if a1 == self.ram.r8(a0 + 7) as u32 + 0x100 { 0x8020_80ff } else { 0x8080_8080 };
        let (mut x, mut y): (u32, u32) = (0x113, 0x60);
        let k = a1.wrapping_sub(0x100);
        if k != 0 {
            x = 0xab;
            y = k.wrapping_mul(0x12).wrapping_add(0x64);
        }
        let text = match a1 {
            0x101 => 0x0020_cd00,
            0x102 => 0x001f_f480,
            0x103 => 0x0020_cd08,
            0 => return 1,
            1..=3 => return 0,
            0x100 => {
                self.f_11176c(0, 5);
                self.f_111e68(0, 0, 0, 0);
                let yy = (self.ram.ri16(0x001f_41ba) as i32).wrapping_add(y as i32).wrapping_sub(0x19);
                let xx = (self.ram.ri16(0x001f_41b8) as i32).wrapping_add(x as i32).wrapping_sub(0x81);
                let pos = (yy as i64 as u64) << 32 | xx as u32 as u64;
                self.f_114eb8(0x00ff_ffff_0000_0000, pos, 0x6c_0000_0164, 0x4000_0000);
                self.f_11c2d8();
                col = 0x80ff_ffff;
                0x0020_ccf8
            }
            0x1ff => return 0,
            _ => return 1,
        };
        self.pause_call(0x001a_e8e0, [text, x, y, col, 1, 0, 0, 0], [0.75, 0.75, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        0
    }

    /// 0x148b48: pause mode 3, the practice menu (data a0: a menu at +0, +0x18 its state, +0x1c a timer, +0x20 the
    /// choice, +0x24 .. +0x35 the settings) stepped with the pad a1: the settings' display flags into the
    /// practice record (*0x1f54f4 bits 0x800000), paused by START, the menu run (13 items by 0x149238; CHARACTER
    /// SELECT 0x1b87e0, CONTROLLER CONFIG 0x147ed0, QUIT 0x147f0c; 0x10 or START on RESUME resumes with the
    /// settings sent to the fight (0x1f4228 .. 0x1f4230, message 0x8000)), the character select's return (state
    /// 3), the quit's fade (state 2), the end: the pause state.
    pub(crate) fn f_148b48(&mut self, a0: u32, a1: u32) -> u32 {
        let (s0, s1, s3) = (a0, a0, a1);
        let st = self.ram.ri32(s0 + 0x18);
        match st {
            2 => {
                let t = self.ram.ri32(s0 + 0x1c) + 1;
                self.ram.wi32(s0 + 0x1c, t);
                if t >= 0xb {
                    self.ram.w32(s0 + 0x18, 0xf0);
                }
                return self.pause_state();
            }
            3 => {
                let t = self.ram.ri32(s0 + 0x1c) + 1;
                self.ram.wi32(s0 + 0x1c, t);
                if t < 0xb {
                    return self.pause_state();
                }
                self.ram.w32(0x001f_5288, self.ram.r32(0x001f_5288) & 0xffff_ffdf);
                self.f_148b1c(s0);
                self.f_12c8f0((-1i32) as u32, 0xa);
                self.f_1c4754((-1i32) as u32);
                self.f_124d2c(1);
                self.ram.w16(PAUSE + 2, 0);
                self.ram.w16(PAUSE, 0xf);
                self.ram.w32(s0 + 0x18, 1);
                return self.pause_state();
            }
            0xf0 | 0xf1 => {
                if st == 0xf0 {
                    self.ram.w32(s0 + 0x18, 0xf1);
                }
                return self.pause_end(s0, 0x20);
            }
            0 => {
                self.ram.w32(s0 + 0x20, 0);
                self.f_124138(s1, 0x0014_9238, 0xd, (-1i32) as u32, (-1i32) as u32);
                self.ram.w8(s1 + 4, 0xff);
                self.ram.w32(0x001f_4224, 0);
                self.ram.wi32(s0 + 0x18, self.ram.ri32(s0 + 0x18) + 1);
                return self.pause_state();
            }
            1 => {}
            _ => return self.pause_state(),
        }
        let rec = self.ram.r32(0x001f_54f4);
        let w = self.ram.r32(rec);
        let on = if self.ram.ri16(s0 + 0x24) == 0xc && w & 0x0100_0000 != 0 { true } else { self.ram.ri16(s0 + 0x2a) == 0 };
        let rec = self.ram.r32(0x001f_54f4);
        let w = self.ram.r32(rec);
        self.ram.w32(rec, if on { w | 0x80_0000 } else { w & 0xff7f_ffff });
        if self.ram.ri16(PAUSE + 2) == 0 {
            if self.ram.r16(s3 + 0xc) & 0x800 != 0 {
                self.f_1c5128(0x300, 2);
                self.ram.w16(PAUSE + 2, 0xf);
                self.ram.w16(PAUSE + 4, 0);
                self.ram.w8(s1 + 7, 1);
                self.ram.w8(s1 + 2, 0);
                self.f_1c4754(0);
            }
        } else if self.ram.ri16(PAUSE + 2) > 0 {
            self.ram.w16(PAUSE + 4, 0);
            let mut c = self.ram.r8(s1 + 2);
            if c == 0xf9 {
                self.ram.w8(s1 + 2, 0);
                let item = self.ram.r8(s1 + 7);
                if item == 0xb {
                    if self.ram.r32(0x001f_4224) == 1 {
                        self.ram.w16(PAUSE + 2, 0);
                        self.ram.w16(PAUSE + 4, 0);
                        self.ram.w16(PAUSE, 0xf);
                        self.ram.w32(s0 + 0x1c, 0);
                        self.ram.w32(s0 + 0x18, 3);
                    }
                } else if item == 0xd && self.ram.r32(0x001f_4224) == 0 {
                    self.f_12c8f0((-1i32) as u32, 0xa);
                    self.f_1c4e64();
                    self.f_1c4754((-1i32) as u32);
                    self.ram.w32(s0 + 0x1c, 0);
                    self.ram.wi32(s0 + 0x18, self.ram.ri32(s0 + 0x18) + 1);
                    return self.pause_state();
                }
                c = self.ram.r8(s1 + 2);
            }
            if c == 0xf8 {
                match self.ram.r8(s1 + 7) {
                    0xb => {
                        let t = self.ram.r32(PRACTICE_TASK);
                        if self.ram.r32(t) == 0xf0 {
                            self.ram.w8(s1 + 2, 0xf9);
                        }
                    }
                    0xc => {
                        self.f_11176c(0, 5);
                        self.f_111e68(0, 0, 0, 0);
                        let yy = self.ram.ri16(0x001f_41ba) as i64 as u64;
                        let xx = self.ram.ri16(0x001f_41b8) as i32 as u32 as u64;
                        self.f_114eb8(0x00ff_ffff_0000_0000, yy << 32 | xx, 0x1c0_0000_0280, 0x4000_0000);
                        self.f_11c2d8();
                    }
                    _ => {}
                }
                return self.pause_state();
            }
            if self.ram.r16(s3 + 0xa) & 0xf == 0 {
                self.f_12416c(s1);
            }
            let b = self.ram.r16(s3 + 0xc);
            let resume = if b & 0x10 != 0 {
                true
            } else if self.ram.r8(s1 + 7) == 1 {
                b & 0x840 != 0
            } else {
                if self.ram.r16(s3 + 0xc) & 0x840 == 0 {
                    return self.pause_state();
                }
                self.ram.w8(s1 + 2, 0xf8);
                match self.ram.r8(s1 + 7) {
                    0xc => {
                        self.f_1c5128(0x300, 9);
                        self.f_147ed0(s1);
                    }
                    0xb => {
                        self.f_1c5128(0x300, 9);
                        let t = self.f_1b87e0(2);
                        self.ram.w32(PRACTICE_TASK, t);
                    }
                    0xd => {
                        self.f_1c5128(0x300, 9);
                        self.f_147f0c(s1, s3);
                    }
                    _ => self.ram.w8(s1 + 2, 0),
                }
                false
            };
            if resume {
                self.f_1c5128(0x300, 4);
                self.ram.w16(PAUSE + 2, 0xfff6);
                self.ram.w16(PAUSE + 4, 0);
                self.ram.w16(PAUSE, 0xf);
                let rec = self.ram.r32(0x001f_54f4);
                self.ram.w32(rec, self.ram.r32(rec) & 0xfe7f_ffff);
                let g = 0x001f_4070;
                self.ram.w32(g + 0x1b8, 0);
                self.ram.wi32(g + 0x1bc, self.ram.ri16(s0 + 0x24) as i32 + 0x11);
                self.ram.w32(g + 0x1c0, 0);
                let h = self.ram.ri16(s0 + 0x28);
                if h != 0 {
                    if h == 2 {
                        self.ram.w32(g + 0x1c0, 0x4000_0000);
                    }
                    self.ram.w32(g + 0x1c0, self.ram.r32(g + 0x1c0) | 0x8000_0000);
                }
                if self.ram.ri16(s0 + 0x2c) != 0 {
                    self.ram.w32(g + 0x1c0, self.ram.r32(g + 0x1c0) | 0x80_0000);
                }
                let h = self.ram.ri16(s0 + 0x2e) as i32;
                if h != 0 {
                    self.ram.w32(g + 0x1c0, ((h << 0x1b) as u32) | self.ram.r32(g + 0x1c0));
                }
                for (o, bit) in [(0x30, 0x100_0000), (0x32, 0x200_0000), (0x34, 0x400_0000)] {
                    if self.ram.ri16(s0 + o) != 0 {
                        self.ram.w32(g + 0x1c0, self.ram.r32(g + 0x1c0) | bit);
                    }
                }
                let rec = self.ram.r32(0x001f_54f4);
                let w = self.ram.r32(rec);
                self.ram.w32(rec, if self.ram.ri16(s0 + 0x26) != 0 { w & 0xffbf_ffff } else { w | 0x40_0000 });
                self.f_124d2c(0x8000);
                return self.pause_state();
            }
        } else {
            if self.ram.ri16(PAUSE + 2) < 0 {
                let v = self.ram.r16(PAUSE + 2).wrapping_add(1);
                self.ram.w16(PAUSE + 2, v);
            }
            if self.ram.ri16(PAUSE + 2) == 0 {
                self.f_1c4754((-1i32) as u32);
            }
            self.ram.w16(PAUSE, 0xf);
            return self.pause_state();
        }
        let v = self.ram.r16(PAUSE + 2) ^ self.ram.r16(PAUSE + 4);
        self.ram.w16(PAUSE, v);
        self.pause_state()
    }

    /// 0x1bbb70: pause mode 1, the debug menu (data a0: a menu at +0, +0x18 its state, +0x1c the choice) stepped
    /// with the pad a1: made (10 items by 0x1bbeb8), paused by START (the sound driver's 0x1c4edc), the menu run
    /// (the tools 0x1bc058 .. 0x1bfed4, the pool's map, the tasks' and models' lists; SELECT ends it; START on item
    /// 1 resumes, 0x1c4ef8), the end: the pause state.
    pub(crate) fn f_1bbb70(&mut self, a0: u32, a1: u32) -> u32 {
        let s0 = a0;
        let st = self.ram.ri32(s0 + 0x18);
        if st != 1 {
            match st {
                0xf0 | 0xf1 => {
                    if st == 0xf0 {
                        self.ram.w32(s0 + 0x18, 0xf1);
                    }
                    return self.pause_end(s0, 0x1c);
                }
                0 => {
                    self.ram.w32(s0 + 0x1c, 0);
                    self.f_124138(s0, 0x001b_beb8, 10, (-1i32) as u32, (-1i32) as u32);
                    self.ram.wi32(s0 + 0x18, self.ram.ri32(s0 + 0x18) + 1);
                    return self.pause_state();
                }
                _ => return self.pause_state(),
            }
        }
        if self.ram.ri16(PAUSE + 2) == 0 {
            if self.ram.r16(a1 + 0xc) & 0x800 != 0 {
                self.f_1c5128(0x300, 2);
                self.ram.w16(PAUSE + 2, 0xf);
                self.ram.w16(PAUSE + 4, 0);
                self.ram.w8(s0 + 7, 1);
                self.ram.w8(s0 + 2, 0);
                self.f_1c4edc();
            }
        } else if self.ram.ri16(PAUSE + 2) > 0 {
            self.ram.w16(PAUSE + 4, 0);
            if self.ram.r8(s0 + 2) == 0xf8 {
                self.ram.w16(PAUSE + 4, 0);
                return self.pause_state();
            }
            if self.ram.r16(a1 + 0xa) & 0xf == 0 {
                self.f_12416c(s0);
            }
            if self.ram.r16(a1 + 0xc) & 0x100 != 0 {
                self.f_1c5128(0x300, 6);
                self.ram.w32(s0 + 0x18, 0xf0);
            }
            if self.ram.r8(s0 + 7) == 1 {
                if self.ram.r16(a1 + 0xc) & 0x800 != 0 {
                    self.f_1c5128(0x300, 4);
                    self.ram.w16(PAUSE + 2, 0xfffc);
                    self.ram.w16(PAUSE + 4, 0);
                    self.ram.w16(PAUSE, 0xf);
                    self.f_1c4ef8();
                    return self.pause_state();
                }
                if self.ram.r16(a1 + 0x10) & 1 != 0 {
                    self.ram.w16(PAUSE + 4, 0xf);
                }
            } else {
                if self.ram.r16(a1 + 0xc) & 0x800 == 0 {
                    return self.pause_state();
                }
                self.f_1c5128(0x300, 9);
                self.ram.w8(s0 + 2, 0xf8);
                match self.ram.r8(s0 + 7) {
                    2 => {
                        self.f_1bc058(s0);
                    }
                    3 => {
                        self.f_1be5ec(s0);
                    }
                    4 => {
                        self.f_1bd234(s0);
                    }
                    5 => {
                        self.f_1beb60(s0);
                    }
                    6 => {
                        self.f_1bf22c(s0);
                    }
                    7 => {
                        self.f_1bfed4(s0);
                    }
                    8 => {
                        self.f_123860(POOL);
                        self.ram.w8(s0 + 2, 0);
                    }
                    9 => {
                        self.f_125338();
                        self.f_1730f4();
                        self.ram.w8(s0 + 2, 0);
                    }
                    _ => self.ram.w8(s0 + 2, 0),
                }
            }
        } else {
            if self.ram.ri16(PAUSE + 2) < 0 {
                let v = self.ram.r16(PAUSE + 2).wrapping_add(1);
                self.ram.w16(PAUSE + 2, v);
            }
            self.ram.w16(PAUSE, 0xf);
            return self.pause_state();
        }
        let v = self.ram.r16(PAUSE + 2) ^ self.ram.r16(PAUSE + 4);
        self.ram.w16(PAUSE, v);
        self.pause_state()
    }
}

// ---- op 1c, 1e, 21: their functions

impl Machine {
    /// 0x124fa4: the task whose data is a0 moved (unlinked from its list, the node 0x10 bytes before the data: +0
    /// next, +4 previous) to just after the task whose data is a1.
    pub(crate) fn f_124fa4(&mut self, a0: u32, a1: u32) {
        let a3 = a1.wrapping_sub(0x10);
        let v1 = a0.wrapping_sub(0x10);
        let a2 = self.ram.r32(v1);
        let v0 = self.ram.r32(v1 + 4);
        self.ram.w32(v0, a2);
        self.ram.w32(a2.wrapping_add(4), v0);
        let v0 = self.ram.r32(a3);
        self.ram.w32(v1, v0);
        self.ram.w32(v1 + 4, a3);
        self.ram.w32(v0.wrapping_add(4), v1);
        self.ram.w32(a3, v1);
    }

    /// 0x124fd4: the task whose data is a0 moved (unlinked) to just before the task whose data is a1, as the program
    /// links it: the moved node's next is a1's node's next (not a1's node), a1's previous node's previous and a1's
    /// node's previous both become the moved node.
    pub(crate) fn f_124fd4(&mut self, a0: u32, a1: u32) {
        let a3 = a1.wrapping_sub(0x10);
        let v1 = a0.wrapping_sub(0x10);
        let a2 = self.ram.r32(v1);
        let v0 = self.ram.r32(v1 + 4);
        self.ram.w32(v0, a2);
        self.ram.w32(a2.wrapping_add(4), v0);
        let a2 = self.ram.r32(a3 + 4);
        let v0 = self.ram.r32(a3);
        self.ram.w32(v1, v0);
        self.ram.w32(v1 + 4, a3);
        self.ram.w32(a2.wrapping_add(4), v1);
        self.ram.w32(a3 + 4, v1);
    }

    /// 0x18f510: a fogged, blended triangle (PRIM bits | 0x43) through the matrix a1 and the view x projection
    /// (0x1f4590, 0x17ac78) of the three 3D points a2, a3, a4, colour a5 (RGBAQ = a5 | 0x1f4dd0's Q; a5 is also each
    /// vertex's fog byte); the packet is PRIM, RGBAQ, XYZF3, XYZF3, XYZF2 (the GIF tag at 0x205b88), each vertex's x,
    /// y as projected (1/16 pixel) and Z the projection's raw z word. a0 (the 2D drawing's flags) is not read. The
    /// engine draws it as one `Draw2d` whose 4th corner repeats the 3rd (a triangle). The packet bookkeeping, the
    /// "Gif Size Over" check and the DMA kicks (0x1d2460 / 0x11ca8c) are left out (GFX.md); the projections' clip
    /// flags are not tested by the program.
    pub(crate) fn f_18f510(&mut self, a0: u64, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) {
        let _ = a0;
        const VIEW_PROJECTION: u32 = 0x001f_4590;
        const PRIM_BITS: u32 = 0x001f_4e10;
        const RGBAQ_Q: u32 = 0x001f_4dd0;
        let sp = frame_enter(&mut self.ram, 0x70);
        let m: [[f32; 4]; 4] = std::array::from_fn(|r| self.ram.rv4(a1 + 0x10 * r as u32));
        for (k, p) in [a2, a3, a4].into_iter().enumerate() {
            let v = self.ram.rv4(p);
            let o: [f32; 4] = std::array::from_fn(|c| ((m[0][c] * v[0] + m[1][c] * v[1]) + m[2][c] * v[2]) + m[3][c] * v[3]);
            self.ram.wv4(sp + 0x40 + 0x10 * k as u32, o);
        }
        for k in 0..3 {
            self.f_17ac78(sp + 0x10 + 0x10 * k, VIEW_PROJECTION, sp + 0x40 + 0x10 * k, 0, 0, 0, 0, 0.0, 0.0);
        }
        let prim = self.ram.r64(PRIM_BITS) | 0x43;
        let rgbaq = a5 as u64 | self.ram.r64(RGBAQ_Q);
        let fog = (a5 as u64) << 56;
        let xyz: [u64; 3] = std::array::from_fn(|k| {
            let o = sp + 0x10 + 0x10 * k as u32;
            let (x, y, z) = (self.ram.ri32(o) as i64 as u64, self.ram.ri32(o + 4) as i64 as u64, self.ram.ri32(o + 8) as i64 as u64);
            x | y << 16 | z << 32 | fog
        });
        frame_leave(&mut self.ram, sp, 0x70);
        self.gs_regs[0x00] = prim;
        self.gs_regs[0x01] = rgbaq;
        self.gs_regs[0x0c] = xyz[1];
        self.gs_regs[0x04] = xyz[2];
        let xy = |v: u64| [(v & 0xffff) as f32 / 16.0, ((v >> 16) & 0xffff) as f32 / 16.0];
        let b = (rgbaq as u32).to_le_bytes();
        // a triangle: the 4th corner repeats the 3rd; projected coordinates are the field's, as the engine's 3D draws
        self.draws.push(super::super::draw::Draw2d {
            shade: None,
            xy: [xy(xyz[0]), xy(xyz[1]), xy(xyz[2]), xy(xyz[2])],
            uv: [[0.0; 2]; 4],
            tex: None,
            rgba: b,
            tex_alpha: false,
            z: xyz.iter().map(|&v| ((v >> 32) & 0xff_ffff) as u32).max().unwrap_or(0),
            prim: prim as u32,
            alpha: self.gs_alpha,
            halved: true,
        });
    }

    /// 0x1d7688: libvu0's sine / cosine kernel (its inputs and outputs are VU0 registers): t (vf6.x, the angle
    /// shifted by the caller so that sin t is the angle's cosine) through the odd polynomial of the coefficients at
    /// 0x1f9330 (t + c3 t^3 + c2 t^5 + c1 t^7 + c0 t^9, vf4.y), and the other as sqrt(1 - s^2) (VSQRT, of the
    /// magnitude), negated when a3 (the angle negative): (vf4.x, vf4.y) = (the angle's sine, its cosine).
    pub(crate) fn f_1d7688(&mut self, a3: u32, f12: f32) -> (f32, f32) {
        let c = self.ram.rv4(0x001f_9330);
        let t = f12;
        let t2 = t * t;
        let mut v8 = c.map(|k| k * t);
        v8 = v8.map(|k| k * t2);
        let mut x = t + v8[3];
        for k in v8.iter_mut().take(3) {
            *k *= t2;
        }
        x += v8[2];
        for k in v8.iter_mut().take(2) {
            *k *= t2;
        }
        x += v8[1];
        v8[0] *= t2;
        x += v8[0];
        let s = x;
        let q = (1.0 - s * s).abs().sqrt();
        (if a3 != 0 { 0.0 - q } else { 0.0 + q }, s)
    }

    /// The rotation matrices' shared part (0x1d7700 / 0x1d77a8 / 0x1d7850): the angle f12 made the kernel's input
    /// (pi/2 - a, or a + pi/2 for a negative angle) and its (sine, cosine).
    fn w_ops_rot_sc(&mut self, f12: f32) -> (f32, f32) {
        const HALF_PI: f32 = f32::from_bits(0x3fc9_0fdb);
        let (t, neg) = if f12 < 0.0 { (HALF_PI + f12, 1) } else { (HALF_PI - f12, 0) };
        self.f_1d7688(neg, t)
    }

    /// The four rows of a1 through the rows `r` (VMULAx / VMADDAy / VMADDAz / VMADDw) into a0.
    fn w_ops_rot_apply(&mut self, a0: u32, a1: u32, r: [[f32; 4]; 4]) {
        for k in 0..4 {
            let v = self.ram.rv4(a1 + 0x10 * k);
            let o: [f32; 4] = std::array::from_fn(|c| ((r[0][c] * v[0] + r[1][c] * v[1]) + r[2][c] * v[2]) + r[3][c] * v[3]);
            self.ram.wv4(a0 + 0x10 * k, o);
        }
    }

    /// 0x1d7700: sceVu0RotMatrixZ: a0 = the matrix a1 turned about z by f12 (rows (c, s, 0, 0), (-s, c, 0, 0),
    /// (0, 0, 1, 0), (0, 0, 0, 1)).
    pub(crate) fn f_1d7700(&mut self, a0: u32, a1: u32, f12: f32) {
        let (s, c) = self.w_ops_rot_sc(f12);
        let r = [[c, s, 0.0, 0.0], [0.0 - s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        self.w_ops_rot_apply(a0, a1, r);
    }

    /// 0x1d77a8: sceVu0RotMatrixX: a0 = the matrix a1 turned about x by f12 (rows (1, 0, 0, 0), (0, c, s, 0),
    /// (0, -s, c, 0), (0, 0, 0, 1)).
    pub(crate) fn f_1d77a8(&mut self, a0: u32, a1: u32, f12: f32) {
        let (s, c) = self.w_ops_rot_sc(f12);
        let r = [[1.0, 0.0, 0.0, 0.0], [0.0, c, s, 0.0], [0.0, 0.0 - s, c, 0.0], [0.0, 0.0, 0.0, 1.0]];
        self.w_ops_rot_apply(a0, a1, r);
    }

    /// 0x1d7850: sceVu0RotMatrixY: a0 = the matrix a1 turned about y by f12 (rows (c, 0, -s, 0), (0, 1, 0, 0),
    /// (s, 0, c, 0), (0, 0, 0, 1)).
    pub(crate) fn f_1d7850(&mut self, a0: u32, a1: u32, f12: f32) {
        let (s, c) = self.w_ops_rot_sc(f12);
        let r = [[c, 0.0, 0.0 - s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]];
        self.w_ops_rot_apply(a0, a1, r);
    }

    /// 0x1585b0: the entry of the list at *0x1f6cec (entries +0 a pointer to a record, +8 the next entry; a record
    /// word of 1 ends it) whose record's +0x10 is a0: that record, 0 when none.
    pub(crate) fn f_1585b0(&mut self, a0: u32) -> u32 {
        let mut a1 = self.ram.r32(0x001f_6cec);
        if self.ram.r32(a1) == 1 {
            return 0;
        }
        loop {
            let v1 = self.ram.r32(a1);
            if self.ram.r32(v1.wrapping_add(0x10)) == a0 {
                return v1;
            }
            a1 = self.ram.r32(a1.wrapping_add(8));
            if self.ram.r32(a1) == 1 {
                return 0;
            }
        }
    }

    /// 0x1585f8: 0 (an empty lookup: op 1e.18 finds nothing).
    pub(crate) fn f_1585f8(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x120e1c: the game's angle a0 (0x10000 a turn) in degrees: (a0 * 360) / 65536.
    pub(crate) fn f_120e1c(&mut self, a0: u32) -> f32 {
        (a0.wrapping_mul(0x168) as i32) as f32 * f32::from_bits(0x3780_0000)
    }
}

// ---- op 1d: its functions

/// VU0's identity matrix (VSUB vf0 - vf0, VADD.w vf0, VMR32 three times) stored at `a`: rows (1 0 0 0), (0 1 0 0),
/// (0 0 1 0), (0 0 0 1).
fn identity_at(ram: &mut Ram, a: u32) {
    ram.wv4(a, [1.0, 0.0, 0.0, 0.0]);
    ram.wv4(a + 0x10, [0.0, 1.0, 0.0, 0.0]);
    ram.wv4(a + 0x20, [0.0, 0.0, 1.0, 0.0]);
    ram.wv4(a + 0x30, [0.0, 0.0, 0.0, 1.0]);
}

impl Machine {
    /// 0x105014: a model packet's matrix slot: the packet cursor at *a0's word 0x24 set to the matrix a1, the cursor
    /// moved past the slot (0x50 bytes).
    pub(crate) fn f_105014(&mut self, a0: u32, a1: u32) {
        let v = self.ram.r32(a0);
        self.ram.w32(v + 0x24, a1);
        self.ram.w32(a0, v + 0x50);
    }

    /// 0x105028: the model packet a0's one matrix slot set to the matrix a1 (0x105014 on a cursor of the stack).
    #[allow(unreachable_code, unused_variables)]
    pub(crate) fn f_105028(&mut self, a0: u32, a1: u32) {
        // the packet is only read by the DMA (GFX: packets are not built or patched in the port; a prebuilt packet in
        // a model file is not relocated either, so its cursors are not addresses): nothing to do
        return;
        let sp = frame_enter(&mut self.ram, 0x20);
        self.ram.w32(sp, a0);
        self.ram.w32(sp + 4, a0);
        self.f_105014(sp, a1);
        let v = self.ram.r32(sp);
        self.ram.w32(sp + 4, v);
        frame_leave(&mut self.ram, sp, 0x20);
    }

    /// 0x105054: the model a0's packets (when its flags' bit 0 is set) pointed at the matrices a1: for each of its
    /// parts (the model data at a0+0x1c: +0xc the count, +8 the parts, 0x80 bytes each, their packet at +0xc) the
    /// part's matrix (a1 + part * 0x40) with 0x105028 when the model has no skin (+0x1c 0), else the skinned packet's
    /// matrices with 0x10bf90; then 0x1d2460 (the DMA's wait).
    pub(crate) fn f_105054(&mut self, a0: u32, a1: u32) {
        let s2 = a1;
        if self.ram.r32(a0) & 1 == 0 {
            return;
        }
        let s1 = self.ram.r32(a0 + 0x1c);
        let mut s0: u32 = 0;
        while s0 < self.ram.r32(s1 + 0xc) {
            let v1 = (s0 << 7).wrapping_add(self.ram.r32(s1 + 8));
            let pk = self.ram.r32(v1 + 0xc);
            if self.ram.r32(s1 + 0x1c) == 0 {
                self.f_105028(pk, s2.wrapping_add(s0 << 6));
            } else {
                self.f_10bf90(pk, v1, s2);
            }
            s0 += 1;
        }
        self.f_1d2460();
    }

    /// A skinned packet's record with three matrices: their indices (u16 at the record a1 + 0x10 + `at`, +2, +4,
    /// times 0x40 into the matrices a2) at the cursor's +4, +0x14, +0x24; the cursor moved by count * 0xa0 + 0x60;
    /// the next record (a1 + 0x10 + count * `stride`).
    fn skin_three(&mut self, a0: u32, a1: u32, a2: u32, at: u32, stride: u32) -> u32 {
        let v0 = a1 + 0x10;
        let a3 = self.ram.r32(a0);
        for (k, o) in [(0u32, 4u32), (2, 0x14), (4, 0x24)] {
            let i = self.ram.r16(v0 + at + k) as u32;
            self.ram.w32(a3 + o, a2.wrapping_add(i << 6));
        }
        let n = self.ram.r8(a1 + 1) as u32;
        self.ram.w32(a0, n.wrapping_mul(0xa0).wrapping_add(a3).wrapping_add(0x60));
        n.wrapping_mul(stride).wrapping_add(v0)
    }

    /// A skinned packet's record with one matrix: its index (u16 at the record a1 + 0x18, times 0x40 into the
    /// matrices a2) at the cursor's +4; the cursor moved by count * 0x40 + 0x40; the next record (a1 + 0x10 + count *
    /// `stride`).
    fn skin_one(&mut self, a0: u32, a1: u32, a2: u32, stride: u32) -> u32 {
        let v0 = a1 + 0x10;
        let a3 = self.ram.r32(a0);
        let i = self.ram.r16(v0 + 8) as u32;
        self.ram.w32(a3 + 4, a2.wrapping_add(i << 6));
        let n = self.ram.r8(a1 + 1) as u32;
        self.ram.w32(a0, a3.wrapping_add(n << 6).wrapping_add(0x40));
        n.wrapping_mul(stride).wrapping_add(v0)
    }

    /// 0x10bb34: a skinned record (kind 0x1a) of three matrices, 0x18 bytes per vertex.
    pub(crate) fn f_10bb34(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_three(a0, a1, a2, 0x10, 0x18)
    }

    /// 0x10bb94: a skinned record (kind 0x18) of three matrices, 0x18 bytes per vertex.
    pub(crate) fn f_10bb94(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_three(a0, a1, a2, 0x10, 0x18)
    }

    /// 0x10bbf4: a skinned record (kind 0x1b) of one matrix, 0x10 bytes per vertex.
    pub(crate) fn f_10bbf4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_one(a0, a1, a2, 0x10)
    }

    /// 0x10bc2c: a skinned record (kind 0x1f) of three matrices, 0x30 bytes per vertex.
    pub(crate) fn f_10bc2c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_three(a0, a1, a2, 0x10, 0x30)
    }

    /// 0x10bc8c: a skinned record (kind 0x1c) of three matrices, 0x30 bytes per vertex.
    pub(crate) fn f_10bc8c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_three(a0, a1, a2, 0x10, 0x30)
    }

    /// 0x10bcec: a skinned record (kind 0x20) of one matrix, 0x18 bytes per vertex.
    pub(crate) fn f_10bcec(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_one(a0, a1, a2, 0x18)
    }

    /// 0x10bd28: a skinned record (kind 0x25) of three matrices, 0x30 bytes per vertex.
    pub(crate) fn f_10bd28(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_three(a0, a1, a2, 0x10, 0x30)
    }

    /// 0x10bd88: a skinned record (kind 0x26) of one matrix, 0x18 bytes per vertex.
    pub(crate) fn f_10bd88(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_one(a0, a1, a2, 0x18)
    }

    /// 0x10bdc4: a skinned record (kind 6) of three matrices (indices at +0x28), 0x20 bytes per vertex.
    pub(crate) fn f_10bdc4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_three(a0, a1, a2, 0x18, 0x20)
    }

    /// 0x10be20: a skinned record (kind 7) of one matrix, 0x10 bytes per vertex.
    pub(crate) fn f_10be20(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_one(a0, a1, a2, 0x10)
    }

    /// 0x10be58: a skinned record (kind 0xb) of three matrices (indices at +0x28), 0x38 bytes per vertex.
    pub(crate) fn f_10be58(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_three(a0, a1, a2, 0x18, 0x38)
    }

    /// 0x10beb8: a skinned record (kind 0xc) of one matrix, 0x18 bytes per vertex.
    pub(crate) fn f_10beb8(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_one(a0, a1, a2, 0x18)
    }

    /// 0x10bef4: a skinned record (kind 0x11) of three matrices (indices at +0x28), 0x38 bytes per vertex.
    pub(crate) fn f_10bef4(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_three(a0, a1, a2, 0x18, 0x38)
    }

    /// 0x10bf54: a skinned record (kind 0x12) of one matrix, 0x18 bytes per vertex.
    pub(crate) fn f_10bf54(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.skin_one(a0, a1, a2, 0x18)
    }

    /// 0x10bf90: a skinned model part's packet a0 pointed at the matrices a2: the part a1's records (+4 the first,
    /// +2 their count) walked by kind (their byte 0, the jump table at 0x1fb5e0 for kinds 6..0x28), each kind's
    /// function writing the matrix addresses into the packet at the cursor (a stack pair: the cursor, its previous
    /// value) and giving the next record; an unknown kind keeps the record (the program does the same).
    #[allow(unreachable_code, unused_variables)]
    pub(crate) fn f_10bf90(&mut self, a0: u32, a1: u32, a2: u32) {
        // the packet is only read by the DMA (GFX: packets are not built or patched in the port; a prebuilt packet in
        // a model file is not relocated either, so its cursors are not addresses): nothing to do
        return;
        let s3 = a1;
        let s1 = a2;
        let mut s0 = self.ram.r32(s3 + 4);
        let sp = frame_enter(&mut self.ram, 0x10);
        self.ram.w32(sp, a0);
        self.ram.w32(sp + 4, a0);
        self.f_10ac48(sp);
        let v = self.ram.r32(sp);
        self.ram.w32(sp + 4, v);
        let mut s2: u32 = 0;
        while s2 < self.ram.r16(s3 + 2) as u32 {
            let kind = self.ram.r8(s0);
            s0 = match kind {
                6 => self.f_10bdc4(sp, s0, s1),
                7 => self.f_10be20(sp, s0, s1),
                0xb => self.f_10be58(sp, s0, s1),
                0xc => self.f_10beb8(sp, s0, s1),
                0x11 => self.f_10bef4(sp, s0, s1),
                0x12 => self.f_10bf54(sp, s0, s1),
                0x18 => self.f_10bb94(sp, s0, s1),
                0x1a => self.f_10bb34(sp, s0, s1),
                0x1b => self.f_10bbf4(sp, s0, s1),
                0x1c => self.f_10bc8c(sp, s0, s1),
                0x1f => self.f_10bc2c(sp, s0, s1),
                0x20 => self.f_10bcec(sp, s0, s1),
                0x25 => self.f_10bd28(sp, s0, s1),
                0x26 => self.f_10bd88(sp, s0, s1),
                0x28 => self.f_10ac28(sp, s0 + 0x10, s0),
                _ => s0,
            };
            let v = self.ram.r32(sp);
            self.ram.w32(sp + 4, v);
            s2 += 1;
        }
        let v = self.ram.r32(sp);
        self.ram.w32(sp, v.wrapping_add(0x10));
        frame_leave(&mut self.ram, sp, 0x10);
    }

    /// 0x124830: a block of a2 bytes (+0x10 of header) from the game's pool (0x1f4e78) linked at the head of the list
    /// a0 of the lists at 0x1f4e90 (0x10 bytes each: +0 the first, +4 the last), its word 8 a1 and 0xc 0: its data
    /// (the block + 0x10), 0 when the pool is short.
    pub(crate) fn f_124830(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let b = self.f_123544(0x001f_4e78, a2.wrapping_add(0x10));
        if b == 0 {
            return 0;
        }
        let l = (a0 << 4).wrapping_add(0x001f_4e90);
        let first = self.ram.r32(l);
        self.ram.w32(b, first);
        self.ram.w32(b + 4, l);
        self.ram.w32(first + 4, b);
        self.ram.w32(l, b);
        self.ram.w32(b + 8, a1);
        self.ram.w32(b + 0xc, 0);
        b + 0x10
    }

    /// 0x1584a0: the matrix of the bone a2 of the model object a1 by the bone map of the fighter's record a0 (its
    /// word 0 bit 2 picks the map at +0x2c, else +0x28: a count (i16) then the indices (i16); indices below the count
    /// are mapped): the object's matrix (its +0x1c + slot * 0x40), 0 when the object has no such bone.
    pub(crate) fn f_1584a0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let s0 = a1;
        let t = if self.ram.r32(a0) & 4 != 0 { self.ram.r32(a0 + 0x2c) } else { self.ram.r32(a0 + 0x28) };
        let n = self.ram.ri16(t) as i32 as u32;
        let b = if a2 < n { self.ram.ri16(t + 2 + (a2 << 1)) as i32 as u32 } else { a2 };
        let k = self.f_16e40c(s0, b);
        if (k as i32) < 0 {
            0
        } else {
            (k << 6).wrapping_add(self.ram.r32(s0 + 0x1c))
        }
    }

    /// 0x16e510: the model object a0 linked into the model objects' list (0x1f6ce0: +0 the count (u16), +8 the list's
    /// head): count + 1, the object's link (a0 + 4) inserted before the head's next (the object's +4 itself, its link's
    /// +4 the head, +8 the head's old next).
    pub(crate) fn f_16e510(&mut self, a0: u32) {
        let a2 = 0x001f_6ce0;
        let c = self.ram.r16(a2).wrapping_add(1);
        self.ram.w16(a2, c);
        let a1 = a0 + 4;
        let v1 = self.ram.r32(a2 + 8);
        let v0 = self.ram.r32(v1 + 8);
        self.ram.w32(v0 + 4, a1);
        self.ram.w32(a0 + 4, a0);
        self.ram.w32(a1 + 4, v1);
        let v0 = self.ram.r32(v1 + 8);
        self.ram.w32(a1 + 8, v0);
        self.ram.w32(v1 + 8, a1);
    }

    /// 0x16e6fc: the model object a0 reset: word 0 1, its parts / motion / flag words (0x10, 0x1c, 0x24, 0x14, 0x18,
    /// 0xb0, 0xb4, 0xb8) 0, its two matrices (0x30, 0x70) the identity.
    pub(crate) fn f_16e6fc(&mut self, a0: u32) {
        self.ram.w32(a0, 1);
        for o in [0x10, 0x1c, 0x24, 0x14, 0x18, 0xb0, 0xb4, 0xb8] {
            self.ram.w32(a0 + o, 0);
        }
        identity_at(&mut self.ram, a0 + 0x30);
        identity_at(&mut self.ram, a0 + 0x70);
    }

    /// 0x1786b0: a1 model parts (0xb0 bytes each at a0) reset: word 0 0, the matrix at +0x10 the identity, +0x50 /
    /// +0x60 / +0x70 the defaults at 0x1f6cf0 / 0x1f6d00 / 0x1f6d10, +0x80 (0, 0, 0, 1), +0xa0 (0, 0, 0, 1).
    pub(crate) fn f_1786b0(&mut self, a0: u32, a1: u32) {
        let mut i: i32 = 0;
        while i < a1 as i32 {
            let p = (i as u32).wrapping_mul(0xb0).wrapping_add(a0);
            self.ram.w32(p, 0);
            identity_at(&mut self.ram, p + 0x10);
            self.ram.copy(p + 0x50, 0x001f_6cf0, 16);
            self.ram.copy(p + 0x60, 0x001f_6d00, 16);
            self.ram.copy(p + 0x70, 0x001f_6d10, 16);
            self.ram.w32(p + 0x80, 0);
            self.ram.w32(p + 0x84, 0);
            self.ram.w32(p + 0x88, 0);
            self.ram.wf32(p + 0x8c, 1.0);
            self.ram.w32(p + 0xa0, 0);
            self.ram.w32(p + 0xa4, 0);
            self.ram.w32(p + 0xa8, 0);
            self.ram.wf32(p + 0xac, 1.0);
            i += 1;
        }
    }
}

// ---- op 2a: its functions

/// The motion channels' angle scale (gp - 0x7d3c, - 0x7d38, - 0x7d34: 0x10000 / 360) and the key time epsilon
/// (gp - 0x7d30).
const MOT_ANGLE_A: u32 = 0x0020_c1b4;
const MOT_ANGLE_B: u32 = 0x0020_c1b8;
const MOT_ANGLE_C: u32 = 0x0020_c1bc;
const MOT_EPSILON: u32 = 0x0020_c1c0;
/// The motion channels' default value vectors (scale 1, rotation 0, position 0; 16 bytes each).
const MOT_DEFAULTS: u32 = 0x001f_6cf0;
/// The angle in degrees of a game angle unit (360 / 0x10000).
const UNIT_DEGREES: f32 = 0.005_493_164;

/// An angle in degrees through the game's 16-bit angle (`x * scale`, truncated, as an i16, back to degrees).
fn wrap_degrees(x: f32, scale: f32) -> f32 {
    ((x * scale) as i32 as i16 as i32 as f32) * UNIT_DEGREES
}

impl Machine {
    /// 0x131724: the fighter a0's camera blend (+0x118 from f12 to +0x11c f13, +0x120 the step for a1 frames at 60
    /// a second) unless +0x12c bit 0x10.
    pub(crate) fn f_131724(&mut self, a0: u32, a1: u32, f12: f32, f13: f32) {
        if self.ram.r32(a0 + 0x12c) & 0x10 == 0 {
            self.ram.wf32(a0 + 0x118, f12);
            self.ram.wf32(a0 + 0x11c, f13);
            let t = a1 as i32 as f32 / 60.0;
            self.ram.wf32(a0 + 0x120, (f13 - f12) / t);
        }
    }

    /// 0x13176c: 0x131724 with the step (f13 - f12) / ((f13 - f12) + a1 / 60).
    pub(crate) fn f_13176c(&mut self, a0: u32, a1: u32, f12: f32, f13: f32) {
        if self.ram.r32(a0 + 0x12c) & 0x10 == 0 {
            self.ram.wf32(a0 + 0x118, f12);
            self.ram.wf32(a0 + 0x11c, f13);
            let d = f13 - f12;
            let t = a1 as i32 as f32 / 60.0;
            self.ram.wf32(a0 + 0x120, d / (d + t));
        }
    }

    /// 0x131804: the fight flow's (0x1f54f4) request 0x15 for the fighter a0's character (+4), message 0x100 to every
    /// task; the request word afterwards (0 when a task took it).
    pub(crate) fn f_131804(&mut self, a0: u32) -> u32 {
        let flow = self.ram.r32(0x001f_54f4);
        self.ram.w32(flow + 0x34, 0x15);
        let flow = self.ram.r32(0x001f_54f4);
        self.ram.wi32(flow + 0x38, self.ram.ri16(a0 + 4) as i32);
        self.f_124d2c(0x100);
        self.ram.r32(self.ram.r32(0x001f_54f4) + 0x34)
    }

    /// 0x132340: the fighter a0's voice number of its character (+0xe) from the table 0x1f5e20, or 0x120 for a
    /// beast form (+0x12 & 0xf).
    pub(crate) fn f_132340(&mut self, a0: u32) -> u32 {
        if self.ram.r16(a0 + 0x12) & 0xf == 0 {
            let k = self.ram.ri16(a0 + 0xe) as i32;
            return self.ram.ri16((k * 2) as u32 + 0x001f_5e20) as i32 as u32;
        }
        0x120
    }

    /// 0x132370: the same as 0x132340 (a second copy in the program).
    pub(crate) fn f_132370(&mut self, a0: u32) -> u32 {
        if self.ram.r16(a0 + 0x12) & 0xf == 0 {
            let k = self.ram.ri16(a0 + 0xe) as i32;
            return self.ram.ri16((k * 2) as u32 + 0x001f_5e20) as i32 as u32;
        }
        0x120
    }

    /// 0x132454: the voice a1 made the fighter a0's own: the human voices 0x23a..0x23f by their tables (0x23a / 0x23b
    /// one of two at random), the beast's 0x23c..0x23f by 0x1f5da0, indexed by the character (+0xe); others as
    /// they are.
    pub(crate) fn f_132454(&mut self, a0: u32, a1: u32) -> u32 {
        let n = a1 as i32;
        let table = if self.ram.r16(a0 + 0x12) & 0xf == 0 {
            match n.wrapping_sub(0x23a) {
                0 | 1 => {
                    let r = self.f_1ebc38() as i32;
                    if (r >> 16) & 1 == 0 {
                        0x001f_5e60
                    } else {
                        0x001f_5e40
                    }
                }
                2 => 0x001f_5dc0,
                3 => 0x001f_5d80,
                4 => 0x001f_5d60,
                5 => 0x001f_5d40,
                _ => return a1,
            }
        } else {
            if !(0x23c..0x240).contains(&n) {
                return a1;
            }
            0x001f_5da0
        };
        let k = self.ram.ri16(a0 + 0xe) as i32;
        self.ram.ri16((k * 2) as u32 + table) as i32 as u32
    }

    /// 0x145634: the fight flow's request 7 (0x1f4228) with the value a0 (0x1f422c), message 0x200 to every task.
    pub(crate) fn f_145634(&mut self, a0: u32) {
        self.ram.w32(0x001f_4228, 7);
        self.ram.w32(0x001f_422c, a0);
        self.f_124d2c(0x200);
    }

    /// 0x145664: the fight flow's request 6 (0x1f4228) with the value a0 (0x1f422c), message 0x200 to every task.
    pub(crate) fn f_145664(&mut self, a0: u32) {
        self.ram.w32(0x001f_4228, 6);
        self.ram.w32(0x001f_422c, a0);
        self.f_124d2c(0x200);
    }

    /// 0x1693e0: the motion monitor's record of op 2a.07 (the script a0's fighter, the instruction a2): its line
    /// "br2_braH(%s)" etc. with the fighters' forms ("HUMAN" / "BEAST") added to the monitor's text (0x166548) in
    /// step mode, else sent to the monitor's channel (0x1669c0) when the instruction is in its list (0x16610c adds
    /// it when not).
    pub(crate) fn f_1693e0(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a1;
        let f = self.ram.r32(self.ram.r32(a0 + 0x10) + 0x38);
        if self.f_166078(f) == 0 {
            return;
        }
        let sp = frame_enter(&mut self.ram, 0xa0);
        let s3 = self.ram.r16(f + 0x12) & 0xf != 0;
        let kind = self.ram.ri8(a2 + 2) as i32 as u32;
        let name = |beast: bool| if beast { 0x0020_d220 } else { 0x0020_d228 };
        let n1 = name(s3);
        self.ram.w32(sp + 0x80, self.ram.r32(n1));
        self.ram.w16(sp + 0x84, self.ram.r16(n1 + 4));
        let s0 = self.ram.r16(self.ram.r32(f + 0x24) + 0x12) & 0xf != 0;
        let n2 = name(s0);
        self.ram.w32(sp + 0x90, self.ram.r32(n2));
        self.ram.w16(sp + 0x94, self.ram.r16(n2 + 4));
        if self.f_16622c() != 0 {
            let p = match kind {
                0 => Some((if s3 { 0x0020_23e8 } else { 0x0020_23f8 }, sp + 0x80)),
                1 => Some((if s3 { 0x0020_2408 } else { 0x0020_2418 }, sp + 0x80)),
                2 => Some((if s0 { 0x0020_2428 } else { 0x0020_2438 }, sp + 0x90)),
                3 => Some((if s0 { 0x0020_2448 } else { 0x0020_2458 }, sp + 0x90)),
                4 => Some((0x0020_2468, 0)),
                5 => Some((0x0020_2478, 0)),
                6 => Some((0x0020_2488, 0)),
                _ => None,
            };
            if let Some((fmt, arg)) = p {
                self.f_1ebd30(sp, fmt, [arg, 0, 0, 0, 0, 0]);
            }
            self.f_166548(sp);
        } else {
            let k = self.f_166944(a2) as i32;
            if k == 0 {
                self.f_16610c(a2);
            } else if k > 0 {
                let p = match kind {
                    0 => Some((0x0020_2498, sp + 0x80)),
                    1 => Some((0x0020_24a8, sp + 0x80)),
                    2 => Some((0x0020_24b8, sp + 0x90)),
                    3 => Some((0x0020_24c8, sp + 0x90)),
                    4 => Some((0x0020_24d8, 0)),
                    5 => Some((0x0020_24e8, 0)),
                    6 => Some((0x0020_24f8, 0)),
                    _ => None,
                };
                if let Some((fmt, arg)) = p {
                    self.f_1ebd30(sp, fmt, [arg, 0, 0, 0, 0, 0]);
                }
                self.f_1669c0((k - 1) as u32, sp);
            }
        }
        frame_leave(&mut self.ram, sp, 0xa0);
    }

    /// 0x1696b4: the motion monitor's record of op 2a.17 (the voices; "anm_se(%d)" etc. with the instruction a2's
    /// two i16 values), as 0x1693e0 does.
    pub(crate) fn f_1696b4(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a1;
        if self.f_166078(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x38)) == 0 {
            return;
        }
        let sp = frame_enter(&mut self.ram, 0x80);
        let kind = self.ram.ri8(a2 + 2) as i32 as u32;
        let s0 = self.ram.ri16(a2 + 4) as i32 as u32;
        let s3 = self.ram.ri16(a2 + 6) as i32 as u32;
        // (format, the program's a2 / a3) per kind: 0 none, 1 the first value, 2 the second, 3 both
        const STEP: [(u32, u8); 12] = [
            (0x0020_2508, 1),
            (0x0020_2518, 0),
            (0x0020_2528, 1),
            (0x0020_2540, 1),
            (0x0020_2550, 2),
            (0x0020_2568, 0),
            (0x0020_2578, 0),
            (0x0020_2588, 1),
            (0x0020_25a0, 0),
            (0x0020_25b0, 1),
            (0x0020_25c8, 3),
            (0x0020_25e0, 3),
        ];
        const LIST: [(u32, u8); 12] = [
            (0x0020_25f8, 1),
            (0x0020_2608, 0),
            (0x0020_2618, 1),
            (0x0020_2630, 1),
            (0x0020_2640, 2),
            (0x0020_2658, 0),
            (0x0020_2668, 0),
            (0x0020_2678, 1),
            (0x0020_2690, 0),
            (0x0020_26a8, 1),
            (0x0020_26c0, 3),
            (0x0020_26d8, 3),
        ];
        let args = |w: u8| match w {
            1 => [s0, 0, 0, 0, 0, 0],
            2 => [s3, 0, 0, 0, 0, 0],
            3 => [s0, s3, 0, 0, 0, 0],
            _ => [0; 6],
        };
        if self.f_16622c() != 0 {
            if let Some(&(fmt, w)) = STEP.get(kind as usize) {
                self.f_1ebd30(sp, fmt, args(w));
            }
            self.f_166548(sp);
        } else {
            let k = self.f_166944(a2) as i32;
            if k == 0 {
                self.f_16610c(a2);
            } else if k > 0 {
                if let Some(&(fmt, w)) = LIST.get(kind as usize) {
                    self.f_1ebd30(sp, fmt, args(w));
                }
                self.f_1669c0((k - 1) as u32, sp);
            }
        }
        frame_leave(&mut self.ram, sp, 0x80);
    }

    /// 0x1699d0: the motion monitor's record of op 2a.16 ("br2_zan(%d,%d,%d,%d)" with the instruction a2's four i16
    /// values), as 0x1693e0 does.
    pub(crate) fn f_1699d0(&mut self, a0: u32, a1: u32, a2: u32) {
        let _ = a1;
        if self.f_166078(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x38)) == 0 {
            return;
        }
        let sp = frame_enter(&mut self.ram, 0x80);
        let h = |m: &Self, o: u32| m.ram.ri16(a2 + o) as i32 as u32;
        let args = [h(self, 4), h(self, 6), h(self, 8), h(self, 0xa), 0, 0];
        if self.f_16622c() != 0 {
            self.f_1ebd30(sp, 0x0020_26f0, args);
            self.f_166548(sp);
        } else {
            let k = self.f_166944(a2) as i32;
            if k == 0 {
                self.f_16610c(a2);
            } else if k > 0 {
                self.f_1ebd30(sp, 0x0020_2708, args);
                self.f_1669c0((k - 1) as u32, sp);
            }
        }
        frame_leave(&mut self.ram, sp, 0x80);
    }

    /// 0x16f2c4: the matrix product a0 = a2 x a1: each of a2's four rows through the matrix a1 (VMULAx, VMADDAy,
    /// VMADDAz, VMADDw), a1 read first.
    pub(crate) fn f_16f2c4(&mut self, a0: u32, a1: u32, a2: u32) {
        let m: [[f32; 4]; 4] = std::array::from_fn(|r| self.ram.rv4(a1 + 0x10 * r as u32));
        for r in 0..4u32 {
            let v = self.ram.rv4(a2 + 0x10 * r);
            let o: [f32; 4] = std::array::from_fn(|c| ((v[0] * m[0][c] + v[1] * m[1][c]) + v[2] * m[2][c]) + v[3] * m[3][c]);
            self.ram.wv4(a0 + 0x10 * r, o);
        }
    }

    /// 0x1701ac: the model object a0's root matrix (+0x1c): part 0 (+0x14)'s local matrix rebuilt first unless a1
    /// (0x16ea48 from its rotation +0x70, rows scaled by +0x60, the translation +0x50 added to row 3's xyz), then
    /// the part through the object's two matrices (+0x30, +0x70) and the model's first part or bone (and the
    /// extra root matrix +0x24); part 0's flag 4 set.
    pub(crate) fn f_1701ac(&mut self, a0: u32, a1: u32) {
        let s2 = self.ram.r32(a0 + 0x14);
        if a1 == 0 {
            let s0 = s2 + 0x10;
            self.f_16ea48(s0, s2 + 0x70);
            self.f_16e968(s0, s0, s2 + 0x60);
            let t = self.ram.rv4(s2 + 0x50);
            let mut r3 = self.ram.rv4(s0 + 0x30);
            for k in 0..3 {
                r3[k] += t[k];
            }
            self.ram.wv4(s0 + 0x30, r3);
        }
        let sp = frame_enter(&mut self.ram, 0x40);
        self.f_16f2c4(sp, a0 + 0x30, a0 + 0x70);
        self.f_16f2c4(sp, sp, s2 + 0x10);
        let model = self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c);
        if self.ram.r32(model + 0x1c) == 0 {
            let b = self.ram.r32(model + 8) + 0x10;
            self.f_16f2c4(self.ram.r32(a0 + 0x1c), b, sp);
        } else {
            let b = self.ram.r32(self.ram.r32(self.ram.r32(a0 + 0x10) + 0x1c) + 0x18) + 0x10;
            self.f_16f2c4(self.ram.r32(a0 + 0x1c), b, sp);
            let extra = self.ram.r32(a0 + 0x24);
            if extra != 0 {
                let out = self.ram.r32(a0 + 0x1c);
                self.f_16f2c4(out, extra, out);
            }
        }
        frame_leave(&mut self.ram, sp, 0x40);
        self.ram.w32(s2, self.ram.r32(s2) | 4);
    }

    /// 0x1702bc: the model object a0 turned to the direction a1 (a game angle): its rotation (+0x70) turned by a1
    /// less the root's facing (0x120c5c of the root's row 2's x / z), the root rebuilt, the position (+0xa0) moved
    /// by how much the root's position moved (so the turn is about the root); part 0's flag 4 cleared.
    pub(crate) fn f_1702bc(&mut self, a0: u32, a1: u32) {
        if self.ram.r32(self.ram.r32(a0 + 0x14)) & 4 == 0 {
            self.f_1701ac(a0, 0);
        }
        let root = self.ram.r32(a0 + 0x1c);
        let dir = self.f_120c5c(self.ram.rf32(root + 0x20), self.ram.rf32(root + 0x28)) as i32;
        let before = self.ram.rv4(self.ram.r32(a0 + 0x1c) + 0x30);
        let turn = (a1 as i32 as f32 - dir as f32) as i32;
        self.f_16e9c4(a0 + 0x70, a0 + 0x70, turn as u32);
        self.f_1701ac(a0, 1);
        let after = self.ram.rv4(self.ram.r32(a0 + 0x1c) + 0x30);
        let d: [f32; 4] = std::array::from_fn(|k| before[k] - after[k]);
        let p = self.ram.rv4(a0 + 0xa0);
        self.ram.wv4(a0 + 0xa0, std::array::from_fn(|k| p[k] + d[k]));
        let part = self.ram.r32(a0 + 0x14);
        self.ram.w32(part, self.ram.r32(part) & 0xffff_fffb);
    }

    /// 0x177d3c: the motion a0 (re)bound to its model: for each of its tracks (+0x20: +2 the count, +4 the records,
    /// 0x20 bytes each) whose part (+4, through the part map +0x28 / +0x2c by flag 4) is a part of the model
    /// (+0x30 parts, +8 their channels 0xa0 bytes each, +0x34 the bone map, +0xc the bones 0xb0 bytes each, the
    /// part mask +0x10000 by flag 0x100): the channel's bone set, its scale / rotation / position channels
    /// (+0x10, +0x40, +0x70) given the track, the interpolation (0x179298 or 0x179320) and their value sources (the
    /// bone's +0x50 / +0x60 / +0x70), the start values copied when a channel's flag 2 is on (mirrored by the
    /// part's flags for a flipped motion, flag 4; the position scaled by +4 for flag 0x2000, the rotation doubled
    /// for 0x1000, the angle wrapped); then every bound part's flagged channels reset to their sources. 0 when the
    /// motion has no tracks, else 1.
    pub(crate) fn f_177d3c(&mut self, a0: u32) -> u32 {
        if self.ram.r32(a0 + 0x20) == 0 {
            return 0;
        }
        let t6 = if self.ram.r32(a0) & 4 == 0 { self.ram.r32(a0 + 0x28) } else { self.ram.r32(a0 + 0x2c) };
        let mut t3 = self.ram.r32(self.ram.r32(a0 + 0x20) + 4);
        // the program's a2 is left from the caller when a track has none of the channel bits
        let mut a2: u32 = 0;
        let mut t4: i32 = 0;
        let flip = |m: &Self, a2: u32, t2: u32, bits: [u32; 3]| {
            let w = m.ram.r32(t2);
            if w & bits[0] != 0 {
                Some(0x10)
            } else if w & bits[1] != 0 {
                Some(0x14)
            } else if w & bits[2] != 0 {
                Some(0x18)
            } else {
                let _ = a2;
                None
            }
        };
        while t4 < self.ram.ri16(self.ram.r32(a0 + 0x20) + 2) as i32 {
            'track: {
                let mut a1 = self.ram.ri16(t3 + 4) as i32;
                if a1 < 0 {
                    break 'track;
                }
                let mut t2 = (a1 as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(a0 + 8));
                if t6 != 0 && a1 < self.ram.ri16(t6) as i32 {
                    a1 = self.ram.ri16(t6 + 2 + (a1 as u32) * 2) as i32;
                    if a1 < 0 {
                        break 'track;
                    }
                }
                if a1 >= self.ram.ri32(a0 + 0x30) {
                    break 'track;
                }
                if self.ram.r32(a0) & 0x400 != 0 {
                    t2 = (a1 as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(a0 + 8));
                }
                let a3 = self.ram.r32(a0);
                if a3 & 0x100 != 0 && self.ram.r32(t2) & 0xff_0000 & a3 == 0 {
                    break 'track;
                }
                let b = self.ram.ri16(self.ram.r32(a0 + 0x34).wrapping_add((a1 as u32) * 2)) as i32;
                if b < 0 {
                    break 'track;
                }
                let v1 = (b as u32).wrapping_mul(0xb0).wrapping_add(self.ram.r32(a0 + 0xc));
                self.ram.w32(t2 + 0xc, v1);
                let t1 = self.ram.r32(t3);
                let interp = if t1 & 0x200_0000 != 0 {
                    Some((0x0017_9298u32, 0x10u32))
                } else if t1 & 0x400_0000 != 0 {
                    Some((0x0017_9320, 0x50))
                } else {
                    None
                };
                if let Some((func, n)) = interp {
                    for (bit, off) in [(1u32, 0x10u32), (2, 0x40), (0x1c, 0x70)] {
                        if t1 & bit != 0 {
                            a2 = t2 + off;
                            self.ram.w32(a2 + 0x20, func);
                            self.ram.w32(a2 + 0x24, n);
                        }
                    }
                }
                self.ram.w32(a2 + 0xc, t3);
                let a3 = self.ram.r32(a2);
                self.ram.w32(a2, a3 & 0xffff_fffe);
                if t1 & 1 != 0 {
                    self.ram.w32(a2 + 0x28, v1 + 0x50);
                    if a3 & 2 != 0 {
                        self.ram.copy(a2 + 0x10, v1 + 0x50, 16);
                        if self.ram.r32(a0) & 4 != 0 {
                            if let Some(o) = flip(self, a2, t2, [0x100, 0x200, 0x400]) {
                                self.ram.wf32(a2 + o, -self.ram.rf32(a2 + o));
                            }
                        }
                        if self.ram.r32(t2) & 0x2000 != 0 {
                            let x = self.ram.rf32(a2 + 0x10);
                            if 0.0 < x {
                                self.ram.wf32(a2 + 0x10, x / self.ram.rf32(t2 + 4));
                            }
                        }
                    }
                }
                if t1 & 2 != 0 {
                    self.ram.w32(a2 + 0x28, v1 + 0x60);
                    if self.ram.r32(a2) & 2 != 0 {
                        self.ram.copy(a2 + 0x10, v1 + 0x60, 16);
                    }
                }
                if t1 & 0x1c != 0 {
                    self.ram.w32(a2 + 0x28, v1 + 0x70);
                    if self.ram.r32(a2) & 2 != 0 {
                        self.ram.copy(a2 + 0x10, v1 + 0x70, 16);
                        if self.ram.r32(a0) & 4 != 0 {
                            if let Some(o) = flip(self, a2, t2, [0x10, 0x20, 0x40]) {
                                self.ram.wf32(a2 + o, -self.ram.rf32(a2 + o));
                            }
                            if self.ram.r32(t2) & 0x80 != 0 {
                                self.ram.wf32(a2 + 0x1c, -self.ram.rf32(a2 + 0x1c));
                            }
                        }
                        if self.ram.r32(t2) & 0x1000 != 0 {
                            let v = self.ram.rv4(a2 + 0x10).map(|x| x * 2.0);
                            self.ram.wv4(a2 + 0x10, v);
                            self.ram.wf32(a2 + 0x14, self.ram.rf32(a2 + 0x14) - 1.0);
                        }
                        let w = wrap_degrees(self.ram.rf32(a2 + 0x1c), self.ram.rf32(MOT_ANGLE_A));
                        self.ram.wf32(a2 + 0x1c, w);
                    }
                }
            }
            t4 += 1;
            t3 = t3.wrapping_add(0x20);
        }
        let mut a3: i32 = 0;
        while a3 < self.ram.ri32(a0 + 0x30) {
            'part: {
                let t2 = (a3 as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(a0 + 8));
                if self.ram.r32(t2 + 0xc) == 0 {
                    break 'part;
                }
                let fl = self.ram.r32(a0);
                if fl & 0x100 != 0 && self.ram.r32(t2) & 0xff_0000 & fl == 0 {
                    break 'part;
                }
                let mut a1 = a3;
                if t6 != 0 && a3 < self.ram.ri16(t6) as i32 {
                    a1 = self.ram.ri16(t6 + 2 + (a3 as u32) * 2) as i32;
                    if a1 < 0 || a1 >= self.ram.ri32(a0 + 0x30) {
                        break 'part;
                    }
                }
                let b = self.ram.ri16(self.ram.r32(a0 + 0x34).wrapping_add((a1 as u32) * 2)) as i32;
                if b < 0 {
                    break 'part;
                }
                let v1 = (b as u32).wrapping_mul(0xb0).wrapping_add(self.ram.r32(a0 + 0xc));
                let scale = self.ram.rf32(MOT_ANGLE_B);
                for k in 0..3u32 {
                    let c = t2 + 0x10 + k * 0x30;
                    let w = self.ram.r32(c);
                    if w & 1 == 0 {
                        continue;
                    }
                    self.ram.w32(c, w & 0xffff_fffe);
                    self.ram.w32(c + 0x28, v1 + 0x50 + k * 0x10);
                    let src = self.ram.r32(c + 0x28);
                    self.ram.copy(c + 0x10, src, 16);
                    if k == 2 {
                        let w = wrap_degrees(self.ram.rf32(c + 0x1c), scale);
                        self.ram.wf32(c + 0x1c, w);
                    }
                }
            }
            a3 += 1;
        }
        1
    }

    /// 0x1782f4: the motion a0 stopped (flag 0x80): every bound part's three channels made still (flags 2, and 1
    /// when the channel has a track, the times cleared; the angle wrapped from the track's value or its source);
    /// with flag 0x20 a part with flag 1 also reset to the default values (0x1f6cf0..), its bone too, the motion's
    /// matrix (+0x38) multiplied by the bone's (+0x10) and its first three rows normalized, the bone's flag 4
    /// cleared.
    pub(crate) fn f_1782f4(&mut self, a0: u32) {
        self.ram.w32(a0, self.ram.r32(a0) | 0x80);
        let mut t3: i32 = 0;
        while t3 < self.ram.ri32(a0 + 0x30) {
            'part: {
                let v1 = (t3 as u32).wrapping_mul(0xa0).wrapping_add(self.ram.r32(a0 + 8));
                let a3 = self.ram.r32(v1 + 0xc);
                if a3 == 0 {
                    break 'part;
                }
                let fl = self.ram.r32(a0);
                if fl & 0x100 != 0 && self.ram.r32(v1) & 0xff_0000 & fl == 0 {
                    break 'part;
                }
                let scale = self.ram.rf32(MOT_ANGLE_C);
                for k in 0..3u32 {
                    let a1 = v1 + 0x10 + k * 0x30;
                    if k == 2 {
                        let x = if self.ram.r32(a1 + 0xc) == 0 { self.ram.rf32(self.ram.r32(a1 + 0x28) + 0xc) } else { self.ram.rf32(a1 + 0x1c) };
                        self.ram.wf32(a1 + 0x1c, wrap_degrees(x, scale));
                    }
                    let w = self.ram.r32(a1);
                    self.ram.w32(a1, if self.ram.r32(a1 + 0xc) != 0 { w | 3 } else { w | 2 });
                    for o in [4, 8, 0xc, 0x20, 0x24] {
                        self.ram.w32(a1 + o, 0);
                    }
                }
                if self.ram.r32(a0) & 0x20 == 0 || self.ram.r32(v1) & 1 == 0 {
                    break 'part;
                }
                for o in [0x10, 0x40, 0x70] {
                    self.ram.w32(v1 + o, self.ram.r32(v1 + o) & 0xffff_fffd);
                }
                self.ram.copy(v1 + 0x20, MOT_DEFAULTS, 16);
                self.ram.copy(v1 + 0x50, MOT_DEFAULTS + 0x10, 16);
                self.ram.copy(v1 + 0x80, MOT_DEFAULTS + 0x20, 16);
                self.ram.copy(a3 + 0x50, MOT_DEFAULTS, 16);
                self.ram.copy(a3 + 0x60, MOT_DEFAULTS + 0x10, 16);
                self.ram.copy(a3 + 0x70, MOT_DEFAULTS + 0x20, 16);
                let m = self.ram.r32(a0 + 0x38);
                self.f_16f2c4(m, m, a3 + 0x10);
                for r in 0..3u32 {
                    let row = self.ram.r32(a0 + 0x38) + 0x10 * r;
                    let v = self.ram.rv4(row);
                    let len2 = (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2];
                    let len = len2.sqrt();
                    let q = if len == 0.0 { f32::MAX } else { super::ps2_div(1.0, len) };
                    self.ram.wv4(row, [v[0] * q, v[1] * q, v[2] * q, 0.0]);
                }
                self.ram.w32(a3, self.ram.r32(a3) & 0xffff_fffb);
            }
            t3 += 1;
        }
    }

    /// 0x1787c4: the motion a1's key (of its key times, +0x20's +4's +0x10, +6 of them, when +4 is negative) before
    /// the time f12 (plus a small epsilon): the index of the last key not after it (-1 none).
    pub(crate) fn f_1787c4(&mut self, a0: u32, f12: f32) -> u32 {
        let r = self.ram.r32(self.ram.r32(a0 + 0x20) + 4);
        // the program's v1 is left from the caller when the motion has no key table; taken as 0
        let mut v1: i32 = 0;
        if self.ram.ri16(r + 4) < 0 {
            let n = self.ram.ri16(r + 6) as i32;
            if n > 0 {
                let tab = self.ram.r32(r + 0x10);
                let x = f12 + self.ram.rf32(MOT_EPSILON);
                while v1 < n {
                    if x < self.ram.rf32(tab + (v1 as u32) * 4) {
                        return (v1 - 1) as u32;
                    }
                    v1 += 1;
                }
            }
        }
        (v1 - 1) as u32
    }

    /// 0x17882c: the motion a0's key a1's time (0 when it has no key table or no such key).
    pub(crate) fn f_17882c(&mut self, a0: u32, a1: u32) -> f32 {
        let r = self.ram.r32(self.ram.r32(a0 + 0x20) + 4);
        if self.ram.ri16(r + 4) < 0 && (a1 as i32) < self.ram.ri16(r + 6) as i32 {
            return self.ram.rf32(a1.wrapping_mul(4).wrapping_add(self.ram.r32(r + 0x10)));
        }
        0.0
    }
}
