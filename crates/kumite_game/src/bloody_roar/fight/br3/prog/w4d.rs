//! The PS2 game's code ported by address (engine addition, `prog`): the memory card. The game's own save / load
//! (0x1c5370..0x1c8440: the card calls waited for (0x1c53f4), the save directory `BASLUS-20212file1` and its files
//! (icon.sys, the icons, the save data), the tasks of each card job (load, save, delete, format) and the message box
//! they show (0x1c80dc), the job task the scripts start (0x1c77ec)), the save data block (0x12d1a0..0x12d3e8), and
//! Sony's libmc entry points (0x1e4240..0x1e5078) as the engine's platform layer: each call answered by the card
//! the Machine holds (`memcard::Card`, slot 1 a directory of files) instead of a request to the IOP's card server.
//!
//! libmc keeps its contract with the game: a call returns at once (0, or the number of the command still running,
//! or -100 before sceMcInit), and sceMcSync (0x1e49c0) reports the command done with its result. The card answers
//! every command at once, so the first sceMcSync finds it done (the wait callback 0x1c5c08, a frame of the tasks,
//! is never needed). libmc's own words stay where libmc has them: the running command at 0x1f9f70, the result the
//! server's reply holds at 0x21a200 (0x21a204 / 0x21a208 the server's and mcman's versions), the RPC client bound
//! (0x218c64).
//!
//! Functions here that hand the address of a stack buffer to another function keep that buffer in the game's RAM, on
//! the stack of the stack buffers (`frame_enter` / `frame_leave`, as `b13b` does) near the top of RAM.
//!
//! State: none (the game's memory; the card's handles in `Machine::card`)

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

// the game's card words (gp - 0x5eec ..)
/// the card's port and slot (0x1c5440)
const MC_PORT: u32 = 0x0020_e004;
const MC_SLOT: u32 = 0x0020_e008;
/// sceMcGetInfo's "formatted" (0x1c54f0)
const MC_FORMAT: u32 = 0x0020_e00c;
/// the function called while a card command runs (0x1c53f4)
const MC_WAIT: u32 = 0x0020_e010;
/// the card's free KB and type (0x1c54f0 by the job task)
const MC_FREE: u32 = 0x0020_e014;
const MC_TYPE: u32 = 0x0020_e018;
/// the message box's text position (0x1c5f44)
const MSG_X: u32 = 0x0020_e01c;
const MSG_Y: u32 = 0x0020_e020;
/// the card path built (0x1c5370) and the save directory's name (0x1c5628)
const PATH: u32 = 0x0021_13f8;
const DIR_NAME: u32 = 0x0021_17f8;
/// "/" and "/*"
const ROOT: u32 = 0x0020_dd80;
const ALL: u32 = 0x0020_dd88;
/// the three icons' buffers and sizes (0x1c5c2c)
const ICONS: u32 = 0x0021_1818;
const ICON_SIZES: u32 = 0x0021_1828;
/// the message box's answer (its task's +4 when it ends with no time left), -1 while it runs
const MSG_ANSWER: u32 = 0x001f_4220;
/// the last card job's outcome (its task's +4)
const JOB_RESULT: u32 = 0x001f_4224;
/// the game's pool
const POOL: u32 = 0x001f_4e78;
/// a load done (0x20dd90), a format done (0x20dd94), the card changed (0x20dd98), the job's port and slot
const LOADED: u32 = 0x0020_dd90;
const FORMATTED: u32 = 0x0020_dd94;
const CHANGED: u32 = 0x0020_dd98;
const JOB_PORT: u32 = 0x0020_dd9c;
const JOB_SLOT: u32 = 0x0020_dda0;
/// the pads' buttons pressed this frame (pad 1)
const PRESSED: u32 = 0x001f_4d3c;

// libmc's words
/// the command running (0: none)
const LIBMC_CMD: u32 = 0x001f_9f70;
/// the RPC client's server (0: libmc not bound, sceMcInit not called)
const LIBMC_BOUND: u32 = 0x0021_8c64;
/// the server's reply: the command's result, the init's versions
const LIBMC_RESULT: u32 = 0x0021_a200;

// the job tasks' updates
const UPDATE_LOAD: u32 = 0x001c_6408;
const UPDATE_LOAD_QUIET: u32 = 0x001c_67d8;
const UPDATE_SAVE: u32 = 0x001c_6a58;
const UPDATE_SAVE_QUIET: u32 = 0x001c_6e5c;
const UPDATE_DELETE: u32 = 0x001c_7140;
const UPDATE_FORMAT: u32 = 0x001c_72d4;
const UPDATE_FORMAT_QUIET: u32 = 0x001c_7558;
const UPDATE_MESSAGE: u32 = 0x001c_80dc;

/// The format strings of the card messages (0x1c5f44's jump table at 0x209770, by message number).
const MESSAGES: [u32; 0x2c] = [
    0x208d08, 0x208d18, 0x208d28, 0x208d68, 0x208de0, 0x208df8, 0x20ddd0, 0x20ddd8, 0x208e30, 0x208e98, 0x208ea8, 0x208eb8, 0x208f20, 0x208f30, 0x208f40, 0x208fa8, 0x208fc0, 0x208fd0, 0x209088,
    0x2090d8, 0x2090f8, 0x2091a8, 0x2091b8, 0x2091c8, 0x2091e0, 0x209208, 0x2091f8, 0x209218, 0x209218, 0x209300, 0x209300, 0x2093e8, 0x2093e8, 0x2094e8, 0x2095f8, 0x209610, 0x208f40, 0x208fa8,
    0x208fc0, 0x209088, 0x209628, 0x209660, 0x2096c0, 0x2090d8,
];

impl Machine {
    /// A function pointer of the game called with no arguments (a ported function, else counted as not ported).
    fn mc_call_ptr(&mut self, f: u32) {
        if self.prog_call(f, [0; 8], [0.0; 8]).is_none() {
            self.not_ported(f);
        }
    }

    /// The game's port and slot words.
    fn mc_port_slot(&self) -> (u32, u32) {
        (self.ram.r32(MC_PORT), self.ram.r32(MC_SLOT))
    }

    /// "/" (two bytes) copied to the path buffer, as the program starts a path.
    fn mc_path_root(&mut self) {
        let a = self.ram.r8(ROOT);
        let b = self.ram.r8(ROOT + 1);
        self.ram.w8(PATH, a);
        self.ram.w8(PATH + 1, b);
    }

    /// A card name of the game (at most 0x3ff bytes, as libmc copies it).
    fn mc_name(&self, a: u32) -> String {
        let s = self.ram.slice(a, 0x3ff);
        let n = s.iter().position(|&b| b == 0).unwrap_or(s.len());
        String::from_utf8_lossy(&s[..n]).into_owned()
    }

    // ---- the game's card calls

    /// 0x1c5370: the card path of the file a0 in the save directory: "/" + the directory's name (0x2117f8) + "/" + a0
    /// built in 0x2113f8: its address.
    pub(crate) fn f_1c5370(&mut self, a0: u32) -> u32 {
        self.mc_path_root();
        self.f_1ebfc4(PATH, DIR_NAME);
        self.f_1ebfc4(PATH, ROOT);
        self.f_1ebfc4(PATH, a0);
        PATH
    }

    /// 0x1c53f4: a card call's outcome: a0 when the call was refused (not 0), else the command waited for
    /// (sceMcSync 0x1e49c0 not blocking, the wait function 0x20e010 called while it runs): its result.
    pub(crate) fn f_1c53f4(&mut self, a0: u32) -> u32 {
        if a0 != 0 {
            return a0;
        }
        let sp = frame_enter(&mut self.ram, 0x10);
        while self.f_1e49c0(1, 0, sp) == 0 {
            let f = self.ram.r32(MC_WAIT);
            self.mc_call_ptr(f);
        }
        let r = self.ram.r32(sp);
        frame_leave(&mut self.ram, sp, 0x10);
        r
    }

    /// 0x1c5440: the card's port a0 and slot a1 and the wait function a2 kept, libmc started (sceMcInit): its result.
    pub(crate) fn f_1c5440(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.ram.w32(MC_PORT, a0);
        self.ram.w32(MC_SLOT, a1);
        self.ram.w32(MC_WAIT, a2);
        self.f_1e4240()
    }

    /// 0x1c5464: the card formatted (sceMcFormat, waited for): its result.
    pub(crate) fn f_1c5464(&mut self) -> u32 {
        let (p, s) = self.mc_port_slot();
        let r = self.f_1e4e90(p, s);
        self.f_1c53f4(r)
    }

    /// 0x1c54b4: the card's state (sceMcGetInfo with no outputs, waited for): 0 the same card, -1 a card put in,
    /// below -10 none.
    pub(crate) fn f_1c54b4(&mut self) -> u32 {
        let (p, s) = self.mc_port_slot();
        let r = self.f_1e4b00(p, s, 0, 0, 0);
        if r != 0 {
            return r;
        }
        self.f_1c53f4(0)
    }

    /// 0x1c54f0: the card's type to a0 and free KB to a1 (any command still running waited for first, sceMcGetInfo
    /// with "formatted" to 0x20e00c): the call's result when not 0; an unformatted card: free -1 and 0; else 0 for a
    /// PS2 card (type 2), -1 for another.
    pub(crate) fn f_1c54f0(&mut self, a0: u32, a1: u32) -> u32 {
        self.f_1e49c0(0, 0, 0);
        let (p, s) = self.mc_port_slot();
        let r = self.f_1e4b00(p, s, a0, a1, MC_FORMAT);
        let r = self.f_1c53f4(r);
        if r != 0 {
            return r;
        }
        if self.ram.r32(MC_FORMAT) == 0 {
            self.ram.w32(a1, u32::MAX);
            return 0;
        }
        if self.ram.r32(a0) ^ 2 == 0 {
            0
        } else {
            u32::MAX
        }
    }

    /// 0x1c5578: does the directory a0 exist? The card's state first (0x1c54b4, its result when not 0), then a
    /// change to "/" + a0 (sceMcChdir, the current directory kept on the stack) and back: the change's result (0, -4
    /// none).
    pub(crate) fn f_1c5578(&mut self, a0: u32) -> u32 {
        let r = self.f_1c54b4();
        if r != 0 {
            return r;
        }
        self.mc_path_root();
        self.f_1ebfc4(PATH, a0);
        let sp = frame_enter(&mut self.ram, 0x50);
        let (p, s) = self.mc_port_slot();
        let c = self.f_1e4da8(p, s, PATH, sp);
        let r = self.f_1c53f4(c);
        if r == 0 {
            let (p, s) = self.mc_port_slot();
            let c = self.f_1e4da8(p, s, sp, 0);
            self.f_1c53f4(c);
        }
        frame_leave(&mut self.ram, sp, 0x50);
        r
    }

    /// 0x1c5628: the save directory a0 made current: its name kept (0x2117f8), the card's state first (0x1c54b4, its
    /// result when not 0), then sceMcChdir to "/" + a0: its result (0, -4 when there is none).
    pub(crate) fn f_1c5628(&mut self, a0: u32) -> u32 {
        let r = self.f_1c54b4();
        if r != 0 {
            return r;
        }
        self.f_1ec3c4(DIR_NAME, a0);
        self.mc_path_root();
        self.f_1ebfc4(PATH, DIR_NAME);
        let (p, s) = self.mc_port_slot();
        let c = self.f_1e4da8(p, s, PATH, 0);
        self.f_1c53f4(c)
    }

    /// 0x1c56b8: the file a0 of the save directory written (made when missing, read / write): a2 bytes from a1, then
    /// closed: the close's result, or the open's error.
    pub(crate) fn f_1c56b8(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        self.f_1c5370(a0);
        let (p, s) = self.mc_port_slot();
        let o = self.f_1e44d8(p, s, PATH, 0x203);
        let fd = self.f_1c53f4(o);
        if (fd as i32) < 0 {
            return fd;
        }
        let w = self.f_1e4880(fd, a1, a2);
        self.f_1c53f4(w);
        let c = self.f_1e45f8(fd);
        self.f_1c53f4(c)
    }

    /// 0x1c574c: the save directory a0 made when missing (sceMcMkdir after the change failed with -4, its error
    /// when it fails; then made current), its icon.sys written from a3 (0x3c4 bytes, -1 when fewer) and the three
    /// icons (the names at a3 + 0x104 / 0x144 / 0x184, the buffers at a1, the sizes at a2): 0, or the first error.
    pub(crate) fn f_1c574c(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if self.f_1c5628(a0) as i32 == -4 {
            self.mc_path_root();
            self.f_1ebfc4(PATH, DIR_NAME);
            let (p, s) = self.mc_port_slot();
            let m = self.f_1e45c0(p, s, PATH);
            let r = self.f_1c53f4(m);
            if r != 0 {
                return r;
            }
            self.f_1c5628(a0);
        }
        if self.f_1c5930(0x0020_8c18, a3, 0x3c4) != 0x3c4 {
            return u32::MAX;
        }
        for k in 0..3 {
            let (buf, size) = (self.ram.r32(a1 + 4 * k), self.ram.r32(a2 + 4 * k));
            let r = self.f_1c56b8(a3 + 0x104 + 0x40 * k, buf, size);
            if r != 0 || k == 2 {
                return r;
            }
        }
        0
    }

    /// 0x1c5864: the file a0 of the save directory (none: the data file, named as the directory) read: a2 bytes to
    /// a1: the bytes read (the close's error instead when it fails), or the open's or the read's error.
    pub(crate) fn f_1c5864(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let a0 = if a0 == 0 { DIR_NAME } else { a0 };
        self.f_1c5370(a0);
        let (p, s) = self.mc_port_slot();
        let o = self.f_1e44d8(p, s, PATH, 1);
        let fd = self.f_1c53f4(o);
        if (fd as i32) < 0 {
            return fd;
        }
        let rd = self.f_1e47a8(fd, a1, a2);
        let n = self.f_1c53f4(rd);
        let c = self.f_1e45f8(fd);
        let c = self.f_1c53f4(c);
        if (n as i32) < 0 {
            return n;
        }
        if c == 0 {
            n
        } else {
            c
        }
    }

    /// 0x1c5930: the file a0 of the save directory (none: the data file) written (made when missing, write only): a2
    /// bytes from a1, flushed, closed: the bytes written (the flush's or the close's error instead), or the open's
    /// or the write's error (closed).
    pub(crate) fn f_1c5930(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let a0 = if a0 == 0 { DIR_NAME } else { a0 };
        self.f_1c5370(a0);
        let (p, s) = self.mc_port_slot();
        let o = self.f_1e44d8(p, s, PATH, 0x202);
        let fd = self.f_1c53f4(o);
        if (fd as i32) < 0 {
            return fd;
        }
        let w = self.f_1e4880(fd, a1, a2);
        let n = self.f_1c53f4(w);
        if (n as i32) < 0 {
            let c = self.f_1e45f8(fd);
            self.f_1c53f4(c);
            return n;
        }
        let f = self.f_1e4ff8(fd);
        let f = self.f_1c53f4(f);
        if f != 0 {
            return f;
        }
        let c = self.f_1e45f8(fd);
        let c = self.f_1c53f4(c);
        if c == 0 {
            n
        } else {
            c
        }
    }

    /// 0x1c5a18: the file a0 of the save directory (none: the data file) deleted: sceMcDelete's result.
    pub(crate) fn f_1c5a18(&mut self, a0: u32) -> u32 {
        let a0 = if a0 == 0 { DIR_NAME } else { a0 };
        self.f_1c5370(a0);
        let (p, s) = self.mc_port_slot();
        let d = self.f_1e4f20(p, s, PATH);
        self.f_1c53f4(d)
    }

    /// 0x1c5a5c: the save directory a0 deleted: made current (0x1c5628, its error), its entries listed ("/" + a0 +
    /// "/*", up to 20 on the stack; the error when negative) and each but "." and ".." deleted (stopping at an
    /// error), back to "/" (its error), then the directory deleted: sceMcDelete's result.
    pub(crate) fn f_1c5a5c(&mut self, a0: u32) -> u32 {
        let r = self.f_1c5628(a0);
        if r != 0 {
            return r;
        }
        self.f_1ebfc4(PATH, ALL);
        let sp = frame_enter(&mut self.ram, 0x500);
        let (p, s) = self.mc_port_slot();
        let g = self.f_1e4c38(p, s, PATH, 0, 0x14, sp);
        let n = self.f_1c53f4(g) as i32;
        if n < 0 {
            frame_leave(&mut self.ram, sp, 0x500);
            return n as u32;
        }
        for k in 0..n.max(0) as u32 {
            let e = sp + k * 0x40 + 0x20;
            let c0 = self.ram.ri8(e);
            if c0 == b'.' as i8 {
                let c1 = self.ram.ri8(e + 1);
                if c1 == 0 {
                    continue;
                }
                if c1 == c0 && self.ram.ri8(e + 2) == 0 {
                    continue;
                }
            }
            if self.f_1c5a18(e) != 0 {
                break;
            }
        }
        frame_leave(&mut self.ram, sp, 0x500);
        let (p, s) = self.mc_port_slot();
        let c = self.f_1e4da8(p, s, ROOT, 0);
        let r = self.f_1c53f4(c);
        if r != 0 {
            return r;
        }
        self.mc_path_root();
        self.f_1ebfc4(PATH, a0);
        let (p, s) = self.mc_port_slot();
        let d = self.f_1e4f20(p, s, a0);
        self.f_1c53f4(d)
    }

    /// 0x1c5bb0: the save directory's name of file a1 into a0: "BASLUS-20212" + "file1" / "file2" / "file3" (the
    /// table 0x1f8f80); the program gives a0 back.
    pub(crate) fn f_1c5bb0(&mut self, a0: u32, a1: u32) {
        self.f_1ec3c4(a0, 0x001f_8f70);
        let name = self.ram.r32(0x001f_8f80 + a1.wrapping_mul(4));
        self.f_1ebfc4(a0, name);
    }

    /// 0x1c5c08: the wait function the job task gives libmc (0x1c5440): a frame of the tasks (0x124c04) and the
    /// frame's end (0x11e788).
    pub(crate) fn f_1c5c08(&mut self) {
        self.f_124c04();
        self.f_11e788();
    }

    /// 0x124c04: every task's update run once with message 0, in ring order (the next task read before each).
    pub(crate) fn f_124c04(&mut self) {
        let head = super::super::ram_map::TASK_HEAD;
        let mut node = head;
        loop {
            let update = self.ram.r32(node + 8);
            let next = self.ram.r32(node);
            if update != 0 {
                self.update(update, node + 0x10, 0);
            }
            node = next;
            if node == head {
                break;
            }
        }
    }

    /// 0x1c5c2c: the three save icons loaded from the disc (cmn/view00.ico, cmn/copy00.ico, cmn/del00.ico, 0x11a09c)
    /// with their sizes (0x11a68c): the buffers to 0x211818, the sizes to 0x211828.
    pub(crate) fn f_1c5c2c(&mut self) {
        for (k, name) in [0x0020_8ca8u32, 0x0020_8cb8, 0x0020_8cc8].into_iter().enumerate() {
            let k = k as u32 * 4;
            let b = self.f_11a09c(name);
            self.ram.w32(ICONS + k, b);
            let n = self.f_11a68c(name);
            self.ram.w32(ICON_SIZES + k, n);
        }
    }

    /// 0x11a68c: F_GetLength: the file a0's size: from the file table (0x11ae64, 0x11af84) when it has it, 0 when
    /// its entry is empty, else from the host's file system in mode 0 (0x11a5c4) or the disc in mode 1 (0x11ba7c);
    /// another mode: "F_GetLength2: file mode error" (0x11fac8). No drive in the engine: the disc's answer (its
    /// search's size in whole sectors) from the engine's file of that name (0x11a4dc, rounded up to sectors).
    pub(crate) fn f_11a68c(&mut self, a0: u32) -> u32 {
        let i = self.f_11ae64(a0) as i32;
        if i >= 0 {
            return self.f_11af84(i as u32);
        }
        if i == -1 {
            return 0;
        }
        match self.ram.ri16(0x0020_df0c) {
            0 => self.f_11a5c4(a0),
            1 => {
                let n = self.f_11a4dc(a0);
                self.f_11b5c0(n) << 11
            }
            _ => {
                self.f_11fac8();
                0
            }
        }
    }

    /// 0x11af84: the size of the file table's entry a0 (12 bytes each from 0x20e4e8's table: +8).
    pub(crate) fn f_11af84(&mut self, a0: u32) -> u32 {
        let t = self.ram.r32(0x0020_e4e8);
        self.ram.r32(a0.wrapping_mul(0xc).wrapping_add(t) + 8)
    }

    /// 0x1c5cbc: the three save icons' buffers given back to the pool.
    pub(crate) fn f_1c5cbc(&mut self) {
        for k in 0..3 {
            let b = self.ram.r32(ICONS + 4 * k);
            self.f_123424(POOL, b);
        }
    }

    /// 0x1c5d10: the save's icon.sys (sceMcIconSys, 0x3c4 bytes at a0) made: cleared, "PS2D", the title a1 (+0xc0,
    /// its second line at byte 0x1c), the background's alpha 0x60, the background colours, the lights and the ambient
    /// (0xb0 bytes from 0x1f8fa0 to +0x10), the icons' names (+0x104 view.ico, +0x144 copy.ico, +0x184 del.ico, the
    /// table 0x208cf8).
    pub(crate) fn f_1c5d10(&mut self, a0: u32, a1: u32) {
        let names = [self.ram.r32(0x0020_8cf8), self.ram.r32(0x0020_8cfc), self.ram.r32(0x0020_8d00)];
        self.f_1ebac8(a0, 0, 0x3c4);
        let magic = self.ram.r32(0x0020_ddc8);
        let b = self.ram.r8(0x0020_ddcc);
        self.ram.w32(a0, magic);
        self.ram.w8(a0 + 4, b);
        self.f_1ec3c4(a0 + 0xc0, a1);
        self.ram.w16(a0 + 6, 0x1c);
        self.ram.w32(a0 + 0xc, 0x60);
        self.ram.copy(a0 + 0x10, 0x001f_8fa0, 0xb0);
        self.f_1ec3c4(a0 + 0x104, names[0]);
        self.f_1ec3c4(a0 + 0x144, names[1]);
        self.f_1ec3c4(a0 + 0x184, names[2]);
    }

    /// 0x1c5f44: the card message a0 (0..0x2b: the format of the table at 0x209770; 4 with the card's free KB)
    /// printed into a stack buffer and, when the message box shows (0x1f5294), drawn at its position (0x20e01c /
    /// 0x20e020 from the screen's origin 0x1f41b8, scale 1, colour 0x80808080, 0x1112f0) and the position the text
    /// ended at kept.
    pub(crate) fn f_1c5f44(&mut self, a0: u32) {
        let sp = frame_enter(&mut self.ram, 0x100);
        if let Some(&fmt) = MESSAGES.get(a0 as usize) {
            let arg = if a0 == 4 { self.ram.r32(MC_FREE) } else { 0 };
            self.f_1ebd30(sp, fmt, [arg, 0, 0, 0, 0, 0]);
        } else {
            // no message: the buffer as the stack had it (taken as empty here)
            self.ram.w8(sp, 0);
        }
        if self.ram.ri16(0x001f_5294) != 0 {
            let x = self.ram.r16(MSG_X).wrapping_add(self.ram.r16(0x001f_41b8));
            self.ram.w16(0x001f_4c14, x);
            let y = self.ram.r16(MSG_Y).wrapping_add(self.ram.r16(0x001f_41ba));
            self.ram.w16(0x001f_4c16, y);
            self.ram.wf32(0x001f_3f3c, 1.0);
            self.ram.wf32(0x001f_3f40, 1.0);
            self.ram.w32(0x001f_3f38, u32::MAX);
            self.ram.w32(0x001f_3f54, 0x8080_8080);
            self.f_1112f0(sp);
            self.f_11c2d8();
            let x = (self.ram.ri16(0x001f_4c14) as i32).wrapping_sub(self.ram.ri16(0x001f_41b8) as i32);
            self.ram.w32(MSG_X, x as u32);
            let y = (self.ram.ri16(0x001f_4c16) as i32).wrapping_sub(self.ram.ri16(0x001f_41ba) as i32);
            self.ram.w32(MSG_Y, y as u32);
        }
        frame_leave(&mut self.ram, sp, 0x100);
    }

    // ---- the card jobs' tasks

    /// A job task's start: none when the task `check` runs already, else the task `update` (priority 1, `size`
    /// bytes: +0 / +8 0) with a0 and a1 at `at` and `at` + 4.
    fn mc_job(&mut self, check: u32, update: u32, size: u32, at: u32, a0: u32, a1: u32) {
        if self.f_1251f0(check) != 0 {
            return;
        }
        let p = self.f_1248ac(1, update, size);
        self.ram.w32(p, 0);
        self.ram.w32(p + 8, 0);
        self.ram.w32(p + at + 4, a1);
        self.ram.w32(p + at, a0);
    }

    /// A job task's end (state 0xf1): state 0xff, the owner's flag (+3 of the word at `owner`) cleared, the outcome
    /// (+4) to 0x1f4224, the data buffer (+0x114) given back when `buffer`, the task removed.
    fn mc_job_end(&mut self, t: u32, owner: u32, buffer: bool) -> u32 {
        self.ram.w32(t, 0xff);
        let o = self.ram.r32(t + owner);
        if o != 0 {
            self.ram.w8(o + 3, 0);
        }
        let r = self.ram.r32(t + 4);
        self.ram.w32(JOB_RESULT, r);
        if buffer {
            let b = self.ram.r32(t + 0x114);
            self.f_123424(POOL, b);
        }
        self.f_1254ac(t);
        0
    }

    /// A job task's start (state 0): outcome 0, file 0, the owner's flag (+3 of the word at `owner`) set.
    fn mc_job_begin(&mut self, t: u32, owner: u32) {
        self.ram.w32(t + 4, 0);
        self.ram.w32(t + 0x10, 0);
        let o = self.ram.r32(t + owner);
        if o != 0 {
            self.ram.w8(o + 3, 1);
        }
    }

    /// The card's state asked again after a message (states 0xb / 0xc of the jobs): None when no card (below -10),
    /// else Some(the message's answer) (negative: still showing).
    fn mc_recheck(&mut self, t: u32) -> Option<i32> {
        self.ram.w32(t + 8, 1);
        let r = self.f_1c54b4() as i32;
        self.ram.w32(t + 8, 0);
        if r < -10 {
            None
        } else {
            Some(self.ram.ri32(MSG_ANSWER))
        }
    }

    /// 0x1c639c: the load job (the task 0x1c6408, 0x128 bytes: +0x11c a0, +0x120 a1) started unless it runs.
    pub(crate) fn f_1c639c(&mut self, a0: u32, a1: u32) {
        self.mc_job(UPDATE_LOAD, UPDATE_LOAD, 0x128, 0x11c, a0, a1);
    }

    /// 0x1c6408: the load job's update: a buffer of the save data's size (0x12d304); "Load OK?" (message 0x16, yes /
    /// no); the card asked again (none: outcome 2), the answer: yes on; "Now loading" while the data file of
    /// BASLUS-20212file1 is read (no directory: "No saved games found", asked again); read whole and accepted
    /// (0x12d1a0): the data applied (0x12d3e8), the game's word 0x20d5f4 from it, "Load complete" (90 frames),
    /// outcome 0xf0, 0x20dd90 1; else "Load failed" (outcome 2 when the read fell short); the end after the message.
    pub(crate) fn f_1c6408(&mut self, a0: u32, a1: u32) -> u32 {
        let t = a0;
        if a1 != 0 || self.ram.r32(t + 8) != 0 {
            return 0;
        }
        match self.ram.ri32(t) {
            0 => {
                self.mc_job_begin(t, 0x11c);
                let n = self.f_12d304();
                self.ram.w32(t + 0x118, n);
                let b = self.f_123544(POOL, n);
                self.ram.w32(t + 0x114, b);
                self.ram.w32(t, 1);
            }
            1 => {
                self.ram.w32(t + 8, 0);
                self.f_1c8060(0, 0x16, 0, 1);
                self.ram.w32(t, 0xb);
            }
            2 => {
                let dir = t + 0x14;
                let file = self.ram.r32(t + 0x10);
                self.f_1c5bb0(dir, file);
                self.ram.w32(t + 8, 1);
                self.f_1c8060(0, 8, u32::MAX, 0);
                if self.f_1c5628(dir) != 0 {
                    self.ram.w32(t + 8, 0);
                    self.f_1c801c();
                    self.ram.w32(t + 8, 0);
                    self.f_1c8060(0, 0x11, 0, 2);
                    self.ram.w32(t, 0xc);
                    return 0;
                }
                let (b, n) = (self.ram.r32(t + 0x114), self.ram.r32(t + 0x118));
                let got = self.f_1c5864(0, b, n);
                self.ram.w32(t + 0xc, got);
                self.f_1c801c();
                self.ram.w32(t + 8, 0);
                let outcome = if self.ram.r32(t + 0xc) == self.ram.r32(t + 0x118) {
                    let b = self.ram.r32(t + 0x114);
                    if self.f_12d1a0(b) == 0 {
                        let b = self.ram.r32(t + 0x114);
                        self.f_12d3e8(b);
                        let v = self.ram.r32(0x001f_4bdc);
                        self.ram.w32(0x0020_d5f4, v);
                        self.f_1c8060(0, 9, 0x5a, 0);
                        self.ram.w32(t + 4, 0xf0);
                        self.ram.w32(LOADED, 1);
                        self.ram.w32(t, 100);
                        return 0;
                    }
                    self.f_1c8060(0, 10, 0x5a, 0);
                    0xf0
                } else {
                    self.f_1c8060(0, 10, 0x5a, 0);
                    2
                };
                self.ram.w32(t + 4, outcome);
                self.ram.w32(t, 100);
            }
            0xb => match self.mc_recheck(t) {
                None => {
                    self.f_1c801c();
                    self.ram.w32(t + 4, 2);
                    self.ram.w32(t, 0xf0);
                }
                Some(a) if a < 0 => {}
                Some(2) | Some(0) => {
                    self.ram.w32(t + 4, 0xf0);
                    self.ram.w32(t, 0xf0);
                }
                Some(_) => self.ram.w32(t, 2),
            },
            0xc => match self.mc_recheck(t) {
                None => {
                    self.f_1c801c();
                    self.ram.w32(t + 4, 2);
                    self.ram.w32(t, 0xf0);
                }
                Some(a) if a < 0 => {}
                Some(2) | Some(0) => {
                    self.ram.w32(t + 4, 0xf0);
                    self.ram.w32(t, 0xf0);
                }
                Some(_) => {
                    self.ram.w32(t + 4, 2);
                    self.ram.w32(t, 0xf0);
                }
            },
            100 => {
                if self.ram.ri32(MSG_ANSWER) >= 0 {
                    return self.mc_job_end(t, 0x11c, true);
                }
            }
            0xf0 | 0xf1 => return self.mc_job_end(t, 0x11c, true),
            _ => {}
        }
        0
    }

    /// 0x1c6770: the quiet load job (the task 0x1c67d8, 0x128 bytes: +0x11c a0, +0x120 a1) started unless the load
    /// job (0x1c6408) runs.
    pub(crate) fn f_1c6770(&mut self, a0: u32, a1: u32) {
        self.mc_job(UPDATE_LOAD, UPDATE_LOAD_QUIET, 0x128, 0x11c, a0, a1);
    }

    /// 0x1c67d8: the quiet load job's update: a buffer of the save data's size; "Now loading." while the data file of
    /// BASLUS-20212file1 is read (no directory: the end); read whole and accepted: applied (0x12d3e8), 0x20d5f4 from
    /// it, "Load complete" (90 frames, closing by itself), outcome 0xf0, 0x20dd90 1; else "Load failed", outcome 10;
    /// the end after the message.
    pub(crate) fn f_1c67d8(&mut self, a0: u32, a1: u32) -> u32 {
        let t = a0;
        if a1 != 0 || self.ram.r32(t + 8) != 0 {
            return 0;
        }
        match self.ram.ri32(t) {
            0 => {
                self.mc_job_begin(t, 0x11c);
                let n = self.f_12d304();
                self.ram.w32(t + 0x118, n);
                let b = self.f_123544(POOL, n);
                self.ram.w32(t + 0x114, b);
                self.ram.w32(t, 1);
            }
            1 => {
                let dir = t + 0x14;
                let file = self.ram.r32(t + 0x10);
                self.f_1c5bb0(dir, file);
                self.ram.w32(t + 8, 1);
                self.f_1c8060(0, 0x1a, u32::MAX, 0);
                if self.f_1c5628(dir) != 0 {
                    self.f_1c801c();
                    self.ram.w32(t + 8, 0);
                    self.ram.w32(t, 0xf0);
                    return 0;
                }
                let (b, n) = (self.ram.r32(t + 0x114), self.ram.r32(t + 0x118));
                let got = self.f_1c5864(0, b, n);
                self.ram.w32(t + 0xc, got);
                self.ram.w32(t + 8, 0);
                let ok = got == self.ram.r32(t + 0x118) && {
                    let b = self.ram.r32(t + 0x114);
                    self.f_12d1a0(b) == 0
                };
                if ok {
                    let b = self.ram.r32(t + 0x114);
                    self.f_12d3e8(b);
                    let v = self.ram.r32(0x001f_4bdc);
                    self.ram.w32(0x0020_d5f4, v);
                    self.f_1c8060(0, 9, 0x5a, 3);
                    self.ram.w32(t + 4, 0xf0);
                    self.ram.w32(LOADED, 1);
                } else {
                    self.f_1c8060(0, 10, 0x5a, 3);
                    self.ram.w32(t + 4, 10);
                }
                self.ram.w32(t, 100);
            }
            100 => {
                if self.ram.ri32(MSG_ANSWER) >= 0 {
                    self.f_1c801c();
                    return self.mc_job_end(t, 0x11c, true);
                }
            }
            0xf0 | 0xf1 => return self.mc_job_end(t, 0x11c, true),
            _ => {}
        }
        0
    }

    /// 0x1c69ec: the save job (the task 0x1c6a58, 0x4ec bytes: +0x4e0 a0, +0x4e4 a1) started unless it runs.
    pub(crate) fn f_1c69ec(&mut self, a0: u32, a1: u32) {
        self.mc_job(UPDATE_SAVE, UPDATE_SAVE, 0x4ec, 0x4e0, a0, a1);
    }

    /// The save directory written (states 2 of the save jobs): "Now saving" (message `msg`, until closed), the icons
    /// loaded, the icon.sys made (+0x11c) with file +0x10's title (0x1f8f90), the directory, icon.sys and the icons
    /// written (0x1c574c, the result to +0xc), the icons given back: the result.
    fn mc_save_dir(&mut self, t: u32, msg: u32) -> u32 {
        self.f_1c8060(0, msg, u32::MAX, 0);
        self.f_1c5c2c();
        let file = self.ram.r32(t + 0x10);
        let title = self.ram.r32(0x001f_8f90 + file.wrapping_mul(4));
        self.f_1c5d10(t + 0x11c, title);
        let r = self.f_1c574c(t + 0x14, ICONS, ICON_SIZES, t + 0x11c);
        self.ram.w32(t + 0xc, r);
        self.f_1c5cbc();
        r
    }

    /// 0x1c6a58: the save job's update: the game's word 0x20d5f4 into the options (0x1f4bdc), the save data made
    /// (0x12d1a8, 0x710 bytes); after a format straight to the save, else "Save OK?" (message 0x15) and the card
    /// asked again (none: outcome 2), yes on; a save directory there: "Overwrite existing save data?" (0x13), asked
    /// again, yes on; none: made with its icons ("Now saving", 0x1c574c; failed: "Save failed", outcome 9); then the
    /// data file written: whole: "Save complete" (90 frames), outcome 0xf0, 0x20dd90 1; else "Save failed",
    /// outcome 9; the end after the message.
    pub(crate) fn f_1c6a58(&mut self, a0: u32, a1: u32) -> u32 {
        let t = a0;
        if a1 != 0 || self.ram.r32(t + 8) != 0 {
            return 0;
        }
        match self.ram.ri32(t) {
            0 => {
                self.mc_job_begin(t, 0x4e0);
                let v = self.ram.r32(0x0020_d5f4);
                self.ram.w32(0x001f_4bdc, v);
                let n = self.f_12d304();
                self.ram.w32(t + 0x118, n);
                let b = self.f_12d1a8();
                self.ram.w32(t + 0x114, b);
                let next = if self.ram.r32(FORMATTED) != 0 { 2 } else { 1 };
                self.ram.w32(t, next);
            }
            1 => {
                self.ram.w32(t + 8, 0);
                self.f_1c8060(0, 0x15, 0, 1);
                self.ram.w32(t, 0xb);
            }
            2 => {
                let dir = t + 0x14;
                let file = self.ram.r32(t + 0x10);
                self.f_1c5bb0(dir, file);
                self.ram.w32(t + 8, 1);
                if self.f_1c5628(dir) == 0 {
                    self.ram.w32(t + 8, 0);
                    self.f_1c8060(0, 0x13, 0, 1);
                    self.ram.w32(t, 0xc);
                    return 0;
                }
                self.mc_save_dir(t, 0xb);
                self.f_1c801c();
                self.ram.w32(t + 8, 0);
                if self.ram.r32(t + 0xc) == 0 {
                    self.ram.w32(t, 3);
                } else {
                    self.f_1c8060(0, 0xd, 0x5a, 0);
                    self.ram.w32(t + 4, 9);
                    self.ram.w32(t, 100);
                }
            }
            3 => {
                self.ram.w32(t + 8, 1);
                self.f_1c8060(0, 0xb, u32::MAX, 0);
                let (b, n) = (self.ram.r32(t + 0x114), self.ram.r32(t + 0x118));
                let w = self.f_1c5930(0, b, n);
                self.ram.w32(t + 0xc, w);
                self.f_1c801c();
                self.ram.w32(t + 8, 0);
                if self.ram.r32(t + 0xc) == self.ram.r32(t + 0x118) {
                    self.f_1c8060(0, 0xc, 0x5a, 0);
                    self.ram.w32(t + 4, 0xf0);
                    self.ram.w32(LOADED, 1);
                } else {
                    self.f_1c8060(0, 0xd, 0x5a, 0);
                    self.ram.w32(t + 4, 9);
                }
                self.ram.w32(t, 100);
            }
            0xb => match self.mc_recheck(t) {
                None => {
                    self.f_1c801c();
                    self.ram.w32(t + 4, 2);
                    self.ram.w32(t, 0xf0);
                }
                Some(a) if a < 0 => {}
                Some(2) | Some(0) => {
                    self.ram.w32(t + 4, 0xf0);
                    self.ram.w32(t, 0xf0);
                }
                Some(_) => self.ram.w32(t, 2),
            },
            0xc => match self.mc_recheck(t) {
                None => {
                    self.f_1c801c();
                    self.ram.w32(t + 4, 2);
                    self.ram.w32(t, 0xf0);
                }
                Some(a) if a < 0 => {}
                Some(2) | Some(0) => {
                    self.ram.w32(t + 4, 0xf0);
                    self.ram.w32(t, 0xf0);
                }
                Some(_) => self.ram.w32(t, 3),
            },
            100 => {
                if self.ram.ri32(MSG_ANSWER) >= 0 {
                    return self.mc_job_end(t, 0x4e0, false);
                }
            }
            0xf0 | 0xf1 => return self.mc_job_end(t, 0x4e0, false),
            _ => {}
        }
        0
    }

    /// 0x1c6df4: the quiet save job (the task 0x1c6e5c, 0x4ec bytes: +0x4e0 a0, +0x4e4 a1) started unless the save
    /// job (0x1c6a58) runs.
    pub(crate) fn f_1c6df4(&mut self, a0: u32, a1: u32) {
        self.mc_job(UPDATE_SAVE, UPDATE_SAVE_QUIET, 0x4ec, 0x4e0, a0, a1);
    }

    /// 0x1c6e5c: the quiet save job's update: 0x20d5f4 into the options, the save data made; the save directory made
    /// with its icons when missing ("Now saving.", failed: "Save failed", outcome 10); the data file written: whole:
    /// "Save complete" (closing by itself), outcome 0xf0, 0x20dd90 1; else "Save failed", outcome 10; after the
    /// message 0x20dd98 cleared and the end.
    pub(crate) fn f_1c6e5c(&mut self, a0: u32, a1: u32) -> u32 {
        let t = a0;
        if a1 != 0 || self.ram.r32(t + 8) != 0 {
            return 0;
        }
        match self.ram.ri32(t) {
            0 => {
                self.mc_job_begin(t, 0x4e0);
                let v = self.ram.r32(0x0020_d5f4);
                self.ram.w32(0x001f_4bdc, v);
                let n = self.f_12d304();
                self.ram.w32(t + 0x118, n);
                let b = self.f_12d1a8();
                self.ram.w32(t + 0x114, b);
                self.ram.w32(t, 1);
            }
            1 => {
                let dir = t + 0x14;
                let file = self.ram.r32(t + 0x10);
                self.f_1c5bb0(dir, file);
                self.ram.w32(t + 8, 1);
                if self.f_1c5628(dir) == 0 {
                    self.ram.w32(t + 8, 0);
                    self.ram.w32(t, 2);
                    return 0;
                }
                self.mc_save_dir(t, 0x19);
                self.ram.w32(t + 8, 0);
                if self.ram.r32(t + 0xc) == 0 {
                    self.ram.w32(t, 2);
                    return 0;
                }
                self.f_1c8060(0, 0xd, 0x5a, 3);
                self.ram.w32(t + 4, 10);
                self.ram.w32(t, 100);
            }
            2 => {
                self.f_1c801c();
                self.ram.w32(t + 8, 1);
                self.f_1c8060(0, 0x19, u32::MAX, 0);
                let (b, n) = (self.ram.r32(t + 0x114), self.ram.r32(t + 0x118));
                let w = self.f_1c5930(0, b, n);
                self.ram.w32(t + 0xc, w);
                self.ram.w32(t + 8, 0);
                if w == self.ram.r32(t + 0x118) {
                    self.f_1c8060(0, 0xc, 0x5a, 3);
                    self.ram.w32(t + 4, 0xf0);
                    self.ram.w32(LOADED, 1);
                } else {
                    self.f_1c8060(0, 0xd, 0x5a, 3);
                    self.ram.w32(t + 4, 10);
                }
                self.ram.w32(t, 100);
            }
            100 => {
                if self.ram.ri32(MSG_ANSWER) >= 0 {
                    self.ram.w32(t, 0xf0);
                    self.ram.w32(CHANGED, 0);
                    self.f_1c801c();
                    return self.mc_job_end(t, 0x4e0, false);
                }
            }
            0xf0 | 0xf1 => return self.mc_job_end(t, 0x4e0, false),
            _ => {}
        }
        0
    }

    /// 0x1c70d4: the delete job (the task 0x1c7140, 0x120 bytes: +0x114 a0, +0x118 a1) started unless it runs.
    pub(crate) fn f_1c70d4(&mut self, a0: u32, a1: u32) {
        self.mc_job(UPDATE_DELETE, UPDATE_DELETE, 0x120, 0x114, a0, a1);
    }

    /// 0x1c7140: the delete job's update: the save directory of file +0x10 deleted when it exists (0x1c5578,
    /// 0x1c5a5c: the result to +0xc), then the end (outcome 0xf0).
    pub(crate) fn f_1c7140(&mut self, a0: u32, a1: u32) -> u32 {
        let t = a0;
        if a1 != 0 || self.ram.r32(t + 8) != 0 {
            return 0;
        }
        match self.ram.ri32(t) {
            0 | 1 => {
                if self.ram.ri32(t) == 0 {
                    self.mc_job_begin(t, 0x114);
                    self.ram.w32(t, 1);
                }
                let dir = t + 0x14;
                let file = self.ram.r32(t + 0x10);
                self.f_1c5bb0(dir, file);
                self.ram.w32(t + 8, 1);
                if self.f_1c5578(dir) == 0 {
                    self.ram.w32(t + 8, 1);
                    let r = self.f_1c5a5c(dir);
                    self.ram.w32(t + 0xc, r);
                }
                self.ram.w32(t + 8, 0);
                self.ram.w32(t, 0xf0);
            }
            0xf0 => {
                self.ram.w32(t + 4, 0xf0);
                return self.mc_job_end(t, 0x114, false);
            }
            0xf1 => return self.mc_job_end(t, 0x114, false),
            _ => {}
        }
        0
    }

    /// 0x1c7268: the format job (the task 0x1c72d4, 0x20 bytes: +0x14 a0, +0x18 a1) started unless it runs.
    pub(crate) fn f_1c7268(&mut self, a0: u32, a1: u32) {
        self.mc_job(UPDATE_FORMAT, UPDATE_FORMAT, 0x20, 0x14, a0, a1);
    }

    /// The format jobs' update (0x1c72d4 / 0x1c7558, their messages `msgs`: ask, formatting, complete, failed; the
    /// failure's outcome `fail`): ask (yes / no), the card asked again (none: outcome 2; no: `fail`), "Now
    /// formatting" while the card is formatted (0x1c5464): "Formatting complete" (90 frames), 0x20dd94 1, outcome 2;
    /// else "Format failed", outcome `fail`; the end after the message.
    fn mc_format_job(&mut self, t: u32, msgs: [u32; 4], fail: u32) -> u32 {
        if self.ram.r32(t + 8) != 0 {
            return 0;
        }
        match self.ram.ri32(t) {
            0 | 1 => {
                if self.ram.ri32(t) == 0 {
                    self.ram.w32(t + 4, 0);
                    self.ram.w32(t + 0x10, 0);
                    let o = self.ram.r32(t + 0x14);
                    if o != 0 {
                        self.ram.w8(o + 3, 1);
                    }
                    self.ram.w32(t, 1);
                    self.f_1c8060(0, msgs[0], 0, 1);
                }
                self.ram.w32(t + 8, 1);
                let r = self.f_1c54b4() as i32;
                self.ram.w32(t + 8, 0);
                let outcome = if r < -10 {
                    self.f_1c801c();
                    2
                } else {
                    match self.ram.ri32(MSG_ANSWER) {
                        a if a < 0 => return 0,
                        2 => {
                            self.ram.w32(t + 4, 0xf0);
                            self.ram.w32(t, 0xf0);
                            return 0;
                        }
                        0 => fail,
                        _ => {
                            self.ram.w32(t, 0xb);
                            return 0;
                        }
                    }
                };
                self.ram.w32(t + 4, outcome);
                self.ram.w32(t, 0xf0);
            }
            0xb => {
                self.ram.w32(t + 8, 1);
                self.f_1c8060(0, msgs[1], u32::MAX, 0);
                let r = self.f_1c5464();
                self.ram.w32(t + 0xc, r);
                self.f_1c801c();
                self.ram.w32(t + 8, 0);
                let outcome = if self.ram.r32(t + 0xc) == 0 {
                    self.f_1c8060(0, msgs[2], 0x5a, 0);
                    self.ram.w32(FORMATTED, 1);
                    2
                } else {
                    self.f_1c8060(0, msgs[3], 0x5a, 0);
                    fail
                };
                self.ram.w32(t + 4, outcome);
                self.ram.w32(t, 0xc);
            }
            0xc => {
                if self.ram.ri32(MSG_ANSWER) >= 0 {
                    return self.mc_job_end(t, 0x14, false);
                }
            }
            0xf0 | 0xf1 => return self.mc_job_end(t, 0x14, false),
            _ => {}
        }
        0
    }

    /// 0x1c72d4: the format job's update ("The memory card is unformatted. Format it?" 0x12, then 0xe / 0xf / 0x10;
    /// failure outcome 9).
    pub(crate) fn f_1c72d4(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            return 0;
        }
        self.mc_format_job(a0, [0x12, 0xe, 0xf, 0x10], 9)
    }

    /// 0x1c74ec: the second format job (the task 0x1c7558, 0x20 bytes: +0x14 a0, +0x18 a1) started unless it runs.
    pub(crate) fn f_1c74ec(&mut self, a0: u32, a1: u32) {
        self.mc_job(UPDATE_FORMAT_QUIET, UPDATE_FORMAT_QUIET, 0x20, 0x14, a0, a1);
    }

    /// 0x1c7558: the second format job's update (the messages 0x27, 0x24, 0x25, 0x26; failure outcome 10).
    pub(crate) fn f_1c7558(&mut self, a0: u32, a1: u32) -> u32 {
        if a1 != 0 {
            return 0;
        }
        self.mc_format_job(a0, [0x27, 0x24, 0x25, 0x26], 10)
    }

    /// 0x1c7770: the job "nothing" (mode 4): no task (the program gives 0).
    pub(crate) fn f_1c7770(&mut self) {}

    /// Directory +0x14 of file +0x10 made current (0x1c5bb0, 0x1c5628 with +8 set while it runs): its result.
    fn mc_try_dir(&mut self, t: u32) -> u32 {
        let dir = t + 0x14;
        let file = self.ram.r32(t + 0x10);
        self.f_1c5bb0(dir, file);
        self.ram.w32(t + 8, 1);
        self.f_1c5628(dir)
    }

    /// The card job task's end of a step: state `v` to +0 and the format flag 0x20dd94 cleared.
    fn mc_77ec_reset(&mut self, t: u32, v: u32) -> u32 {
        self.ram.w32(t, v);
        self.ram.w32(FORMATTED, 0);
        0
    }

    /// The card job task's message `msg` (no time limit, kind 4: continue / retry), then state 8.
    fn mc_77ec_retry(&mut self, t: u32, msg: u32) -> u32 {
        self.f_1c8060(0, msg, 0, 4);
        self.ram.w32(t, 8);
        0
    }

    /// The card job task's answer to a "continue / retry" (states 5..8): None to wait, else where the answer leads:
    /// 2 (retry: state 2, 0x20dd94 cleared) or end (+4 / +0 0xf0) as `retry_on_nonzero` says.
    fn mc_77ec_answer(&mut self, t: u32, retry_on_nonzero: bool) -> u32 {
        let a = self.ram.ri32(MSG_ANSWER);
        if a < 0 {
            return 0;
        }
        if a == 2 {
            self.ram.w32(t + 4, 0xf0);
            self.ram.w32(t, 0xf0);
            return 0;
        }
        if (a != 0) == retry_on_nonzero {
            return self.mc_77ec_reset(t, 2);
        }
        self.ram.w32(t + 4, 0xf0);
        self.ram.w32(t, 0xf0);
        0
    }

    /// 0x1c77ec: the card job task the scripts start (0x1c7780: +0x114 the owner, +0x118 the job: 0 delete, 1 load,
    /// 2 save, 3 format, 4 nothing, 5 quiet load, 6 quiet save): libmc started on the port / slot 0x20dd9c / 0x20dda0
    /// (failing: the end); the card checked ("Now checking" but for 5 / 6; type and free space to 0x20e018 /
    /// 0x20e014): none or another kind of card: "not inserted" (continue / retry), the answers' states 5..8; a card
    /// put in (-1): 0x20dd98 1 (job 6: "The memory card has been exchanged", 0xb); then the save directory looked
    /// for (+0xc, -2 an unformatted card) and the job's task started (state 99 waits for its outcome at 0x1f4224 to
    /// come back as the state: 2 checks the card again, 9 / 10 "exchange the card", 0xf0 the end): an unformatted
    /// card: the load's "unformatted" message, the saves' format jobs; a save with too little space (under 139 KB)
    /// and no save directory: "Insufficient free space" (continue / retry); the end (outcome +4 to 0x1f4224) after.
    pub(crate) fn f_1c77ec(&mut self, a0: u32, a1: u32) -> u32 {
        let t = a0;
        if a1 != 0 || self.ram.r32(t + 8) != 0 {
            return 0;
        }
        let st = self.ram.ri32(t);
        match st {
            0 | 1 => {
                if st == 0 {
                    self.ram.w32(LOADED, 0);
                    self.ram.w32(FORMATTED, 0);
                    self.ram.w32(t + 4, 0);
                    self.ram.w32(t + 0x10, 0);
                    let o = self.ram.r32(t + 0x114);
                    if o != 0 {
                        self.ram.w8(o + 3, 1);
                    }
                    self.ram.w32(t, 1);
                }
                let (p, s) = (self.ram.r32(JOB_PORT), self.ram.r32(JOB_SLOT));
                if self.f_1c5440(p, s, 0x001c_5c08) != 0 {
                    self.ram.w32(t, 0xf0);
                    return 0;
                }
                self.f_1c801c();
                self.ram.w32(t, 2);
                self.ram.w32(CHANGED, 0);
            }
            2 => {
                self.ram.w32(t + 8, 1);
                let m = self.ram.ri32(t + 0x118);
                if !(5..7).contains(&m) {
                    self.f_1c8060(0, 2, u32::MAX, 0);
                }
                let r = self.f_1c54f0(MC_TYPE, MC_FREE);
                self.ram.w32(t + 0xc, r);
                self.ram.w32(t + 8, 0);
                if (r as i32) >= -10 && self.ram.r32(MC_TYPE) != 3 {
                    if self.ram.ri32(t + 0xc) >= 0 {
                        self.ram.w32(t, 3);
                        return 0;
                    }
                    self.ram.w32(CHANGED, 1);
                    if self.ram.ri32(t + 0x118) != 6 {
                        self.ram.w32(t, 3);
                        return 0;
                    }
                    self.ram.w32(t + 8, 0);
                    self.f_1c8060(0, 0x2a, 0, 1);
                    self.ram.w32(t, 0xb);
                    return 0;
                }
                self.f_1c801c();
                let m = self.ram.ri32(t + 0x118);
                if m == 5 || m == 6 {
                    self.f_1c8060(0, if m == 5 { 0x1b } else { 0x1c }, 0, 4);
                    let next = if self.ram.r32(MC_TYPE) == 3 { 8 } else { 7 };
                    self.ram.w32(t, next);
                } else {
                    self.f_1c8060(0, 3, 0, 2);
                    let next = if self.ram.r32(MC_TYPE) == 3 { 6 } else { 5 };
                    self.ram.w32(t, next);
                }
            }
            3 => {
                self.ram.w32(t + 8, 1);
                let dir = t + 0x14;
                let file = self.ram.r32(t + 0x10);
                // 0x1c5bb0 gives its a0 back: the directory's name
                self.f_1c5bb0(dir, file);
                let r = self.f_1c5578(dir);
                self.ram.w32(t + 0xc, r);
                self.ram.w32(t + 8, 0);
                self.f_1c801c();
                self.ram.w32(t, 4);
            }
            4 => {
                self.ram.w32(JOB_RESULT, u32::MAX);
                let m = self.ram.r32(t + 0x118);
                let unformatted = self.ram.ri32(t + 0xc) == -2;
                let low = self.ram.ri32(MC_FREE) < 0x8b;
                match m {
                    0 => self.f_1c70d4(0, 0),
                    1 => {
                        if unformatted {
                            self.f_1c8060(0, 5, 0x5a, 0);
                            self.ram.w32(t, 100);
                            return 0;
                        }
                        self.f_1c639c(0, 0);
                    }
                    2 if !unformatted => {
                        if low {
                            let r = self.mc_try_dir(t);
                            self.ram.w32(t + 8, 0);
                            if r != 0 {
                                self.f_1c8060(0, 0x14, 0, 2);
                                self.ram.w32(t, 6);
                                return 0;
                            }
                        }
                        self.f_1c69ec(0, 0);
                    }
                    2 | 3 => self.f_1c7268(0, 0),
                    4 => self.f_1c7770(),
                    5 => {
                        if unformatted {
                            self.ram.w32(t + 4, 0xf0);
                            self.ram.w32(t, 0xf0);
                            return 0;
                        }
                        let r = self.mc_try_dir(t);
                        self.ram.w32(t + 8, 0);
                        if r != 0 {
                            if low {
                                return self.mc_77ec_retry(t, 0x1f);
                            }
                            self.ram.w32(t, 0xf0);
                            return 0;
                        }
                        self.f_1c6770(0, 0);
                    }
                    6 => {
                        if unformatted {
                            self.ram.w32(t + 8, 0);
                            self.f_1c74ec(0, 0);
                        } else {
                            if self.ram.r32(CHANGED) != 0 {
                                let r = self.mc_try_dir(t);
                                self.ram.w32(t + 8, 0);
                                if r == 0 {
                                    self.f_1c8060(0, 0x2b, 0, 1);
                                    self.ram.w32(t, 0xc);
                                    return 0;
                                }
                            } else {
                                self.ram.w32(t + 8, 0);
                            }
                            if low {
                                let r = self.mc_try_dir(t);
                                self.ram.w32(t + 8, 0);
                                if r != 0 {
                                    return self.mc_77ec_retry(t, 0x20);
                                }
                            }
                            self.f_1c6df4(0, 0);
                        }
                    }
                    _ => return 0,
                }
                self.ram.w32(t, 0x63);
            }
            5 | 6 | 8 => {
                self.ram.w32(t + 8, 1);
                let r = self.f_1c54b4() as i32;
                let gone = if st == 5 { r == 0 } else { r < 0 };
                if gone {
                    if st != 5 {
                        self.ram.w32(CHANGED, 1);
                    }
                    self.ram.w32(t + 8, 0);
                    self.f_1c801c();
                    return self.mc_77ec_reset(t, 2);
                }
                self.ram.w32(t + 8, 0);
                if st == 8 {
                    return self.mc_77ec_answer(t, false);
                }
                return self.mc_77ec_answer(t, true);
            }
            7 => {
                self.ram.w32(t + 8, 1);
                let r = self.f_1c54b4();
                self.ram.w32(t + 8, 0);
                if r == 0 {
                    self.ram.w32(CHANGED, 1);
                    self.f_1c801c();
                    return self.mc_77ec_reset(t, 2);
                }
                return self.mc_77ec_answer(t, false);
            }
            9 => {
                self.ram.w32(t + 8, 0);
                return self.mc_77ec_retry(t, 0x28);
            }
            0xa => {
                self.ram.w32(t + 8, 0);
                return self.mc_77ec_retry(t, 0x29);
            }
            0xb | 0xc => {
                self.ram.w32(t + 8, 1);
                let r = self.f_1c54b4() as i32;
                if r < -10 {
                    self.ram.w32(CHANGED, 1);
                    self.ram.w32(t + 8, 0);
                    self.f_1c801c();
                    self.ram.w32(t, 2);
                    return 0;
                }
                self.ram.w32(t + 8, 0);
                let a = self.ram.ri32(MSG_ANSWER);
                if a < 0 {
                    return 0;
                }
                if a == 2 {
                    self.ram.w32(t + 4, 0xf0);
                    self.ram.w32(t, 0xf0);
                } else if a == 0 {
                    self.ram.w32(t, 0xa);
                } else {
                    self.ram.w32(CHANGED, 0);
                    self.ram.w32(t, 2);
                }
            }
            0x63 => {
                let r = self.ram.ri32(JOB_RESULT);
                if r >= 0 {
                    self.ram.w32(t, r as u32);
                }
            }
            100 => {
                if self.ram.ri32(MSG_ANSWER) >= 0 {
                    self.ram.w32(t, 0xf0);
                }
            }
            0xf0 | 0xf1 => {
                self.ram.w32(t, 0xff);
                let o = self.ram.r32(t + 0x114);
                if o != 0 {
                    self.ram.w8(o + 3, 0);
                }
                let r = self.ram.r32(t + 4);
                self.ram.w32(JOB_RESULT, r);
                self.f_1254ac(t);
            }
            _ => {}
        }
        0
    }

    /// 0x1c801c: the card's messages closed (message 0x10000 to every task: the message box takes it) and the
    /// message position back to its start (16, 188; 0x1f4c0a the screen's x + 16).
    pub(crate) fn f_1c801c(&mut self) {
        self.f_124d2c(0x10000);
        self.ram.w32(MSG_X, 0x10);
        self.ram.w32(MSG_Y, 0xbc);
        let x = (self.ram.r32(MSG_X) as u16).wrapping_add(self.ram.r16(0x001f_41b8));
        self.ram.w16(0x001f_4c0a, x);
    }

    /// 0x1c8060: the card's message box (the task 0x1c80dc, priority 0x1f, 0x1c bytes: +8 a0 the owner, +0xc a1 the
    /// message, +0x10 a3 the kind, +0x14 a2 the frames to show, -1 until closed); the answer 0x1f4220 -1 meanwhile.
    pub(crate) fn f_1c8060(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) {
        let p = self.f_1248ac(0x1f, UPDATE_MESSAGE, 0x1c);
        self.ram.w32(p, 0);
        self.ram.w32(p + 0x10, a3);
        self.ram.w32(p + 0x14, a2);
        self.ram.w32(p + 8, a0);
        self.ram.w32(p + 0xc, a1);
        self.ram.w32(MSG_ANSWER, u32::MAX);
    }

    /// The message box's text position back to its start (16, 188).
    fn mc_msg_home(&mut self) {
        self.ram.w32(MSG_X, 0x10);
        self.ram.w32(MSG_Y, 0xbc);
        let x = (self.ram.r32(MSG_X) as u16).wrapping_add(self.ram.r16(0x001f_41b8));
        self.ram.w16(0x001f_4c0a, x);
    }

    /// The message box's choice (kinds 1, 2, 4): the message and the two choices (`on` when +0x18 is set, `off`
    /// else) drawn; left / right (0xa000) flip it; X / O (0x840) answer it (+4), triangle (0x10) answers 2; then the
    /// end.
    fn mc_msg_choice(&mut self, t: u32, on: u32, off: u32) -> u32 {
        self.ram.w32(t + 0x14, 0);
        self.mc_msg_home();
        let m = self.ram.r32(t + 0xc);
        self.f_1c5f44(m);
        self.f_1c5f44(if self.ram.ri16(t + 0x18) != 0 { on } else { off });
        let pressed = self.ram.r16(PRESSED);
        if pressed & 0xa000 != 0 {
            let v = self.ram.r16(t + 0x18) ^ 1;
            self.ram.w16(t + 0x18, v);
            return 0;
        }
        let answer = if pressed & 0x840 != 0 {
            self.ram.ri16(t + 0x18) as i32 as u32
        } else if pressed & 0x10 != 0 {
            2
        } else {
            return 0;
        };
        self.ram.w32(t + 4, answer);
        self.ram.w32(t, 0xf0);
        0
    }

    /// 0x1c80dc: the card's message box's update. Message 0x10000 (0x1c801c) closes it (state 0xf0) and is taken.
    /// By kind (+0x10): 0 the message from the start position for +0x14 frames (-1: until closed), 3 the same where
    /// the text is, 1 yes / no, 2 continue / cancel, 4 continue / retry (the choice's answer); at the end the answer
    /// (+4) to 0x1f4220 when it had no time left.
    pub(crate) fn f_1c80dc(&mut self, a0: u32, a1: u32) -> u32 {
        let t = a0;
        if a1 != 0 {
            if a1 & 0x10000 == 0 {
                return 0;
            }
            if self.ram.r32(t) != 0xf0 {
                self.ram.w32(t, 0xf0);
            }
            return 1;
        }
        match self.ram.ri32(t) {
            0 | 1 => {
                if self.ram.ri32(t) == 0 {
                    self.ram.w32(t + 4, 0);
                    self.ram.w16(t + 0x18, 0);
                    let o = self.ram.r32(t + 8);
                    if o != 0 {
                        self.ram.w8(o + 3, 1);
                    }
                    self.ram.w32(t, 1);
                }
                match self.ram.r32(t + 0x10) {
                    k @ (0 | 3) => {
                        if k == 0 {
                            self.mc_msg_home();
                        }
                        let m = self.ram.r32(t + 0xc);
                        self.f_1c5f44(m);
                        let n = self.ram.ri32(t + 0x14);
                        if n > 0 {
                            self.ram.w32(t + 0x14, (n - 1) as u32);
                        }
                        if self.ram.r32(t + 0x14) == 0 {
                            self.ram.w32(t, 0xf0);
                        }
                    }
                    1 => return self.mc_msg_choice(t, 0, 1),
                    2 => return self.mc_msg_choice(t, 0x17, 0x18),
                    4 => return self.mc_msg_choice(t, 0x22, 0x23),
                    _ => {}
                }
            }
            0xf0 | 0xf1 => {
                self.ram.w32(t, 0xff);
                let o = self.ram.r32(t + 8);
                if o != 0 {
                    self.ram.w8(o + 3, 0);
                }
                if self.ram.r32(t + 0x14) == 0 {
                    let a = self.ram.r32(t + 4);
                    self.ram.w32(MSG_ANSWER, a);
                }
                self.f_1254ac(t);
            }
            _ => {}
        }
        0
    }

    // ---- the save data

    /// 0x12d1a0: is the save data at a0 accepted? Always (0).
    pub(crate) fn f_12d1a0(&mut self, a0: u32) -> u32 {
        let _ = a0;
        0
    }

    /// 0x12d1a8: the save data made in 0x1f5578 (0x710 bytes): +0x20 0, the game settings (0x4c bytes from 0x1f4bb0)
    /// to +0x64, the options (0x40 bytes from 0x1f4b70) to +0x24: its address.
    pub(crate) fn f_12d1a8(&mut self) -> u32 {
        self.ram.w32(0x001f_5598, 0);
        self.ram.copy(0x001f_55dc, 0x001f_4bb0, 0x4c);
        self.ram.copy(0x001f_559c, 0x001f_4b70, 0x40);
        0x001f_5578
    }

    /// 0x12d304: the save data's size (0x710).
    pub(crate) fn f_12d304(&mut self) -> u32 {
        0x710
    }

    /// 0x12d30c: the save data's 16-byte key (0x1f5578) checked against the game's id (0x20c550's string, each byte
    /// inverted): all equal: the unlock word 0x1f4b70 (halfword) 1; the key cleared.
    pub(crate) fn f_12d30c(&mut self) {
        let id = self.ram.r32(0x0020_c550);
        let mut k = 0u32;
        if self.ram.r8(0x001f_5578) == !self.ram.r8(id) {
            k = 1;
            while k < 0x10 && self.ram.r8(0x001f_5578 + k) == !self.ram.r8(id + k) {
                k += 1;
            }
        }
        if k == 0x10 {
            self.ram.w16(0x001f_4b70, 1);
        }
        for k in 0..0x10 {
            self.ram.w8(0x001f_5578 + k, 0);
        }
    }

    /// 0x12d3e8: the save data at a0 (0x710 bytes) taken: copied to 0x1f5578, the game settings (0x4c bytes) and
    /// the options (0x40) back from it, +0x20 cleared; settings fixed (0x1f4be6 3, 0x1f4be8 0 unless 0 or 4,
    /// 0x1f4bea 6 unless 0 or 6, 0x1f4bec..0x1f4bf2 1), applied (0x1bb208, 0x1bb310), the unlock word cleared and set
    /// again from the key (0x12d30c).
    pub(crate) fn f_12d3e8(&mut self, a0: u32) {
        self.ram.copy(0x001f_5578, a0, 0x710);
        self.ram.copy(0x001f_4bb0, 0x001f_55dc, 0x4c);
        self.ram.copy(0x001f_4b70, 0x001f_559c, 0x40);
        self.ram.w32(0x001f_5598, 0);
        let s = 0x001f_4bb0;
        self.ram.w16(s + 0x36, 3);
        let v = self.ram.ri16(s + 0x38);
        if v != 0 && v != 4 {
            self.ram.w16(s + 0x38, 0);
        }
        let v = self.ram.ri16(s + 0x3a);
        if v != 0 && v != 6 {
            self.ram.w16(s + 0x3a, 6);
        }
        for o in [0x3c, 0x3e, 0x40, 0x42] {
            self.ram.w16(s + o, 1);
        }
        self.f_1bb208(s);
        self.f_1bb310(0x001f_4b70);
        self.ram.w16(0x001f_4b70, 0);
        self.f_12d30c();
        // (engine: the secrets kept open over a save's own, `secrets`)
        self.secrets_apply();
    }

    // ---- libmc, the platform's card (`memcard::Card`) answering its calls

    /// libmc's check before a command: Some(what the call gives) when it is refused (a command running: its
    /// number; libmc not started: -100).
    fn libmc_refused(&self) -> Option<u32> {
        let cmd = self.ram.r32(LIBMC_CMD);
        if cmd != 0 {
            return Some(cmd);
        }
        if self.ram.r32(LIBMC_BOUND) == 0 {
            return Some((-100i32) as u32);
        }
        None
    }

    /// A libmc command `cmd` accepted with the card's answer `result` (the reply's result word): 0.
    fn libmc_issue(&mut self, cmd: u32, result: i32) -> u32 {
        self.ram.w32(LIBMC_RESULT, result as u32);
        self.ram.w32(LIBMC_CMD, cmd);
        0
    }

    /// 0x1e4240: sceMcInit: libmc bound to the card server (the platform's card: always there), its versions
    /// checked (mcserv 0x20a and mcman 0x20e at least, else -120 / -121 and unbound): the server's result (0).
    pub(crate) fn f_1e4240(&mut self) -> u32 {
        self.ram.w32(LIBMC_BOUND, 1);
        self.ram.w32(LIBMC_RESULT, 0);
        self.ram.w32(LIBMC_RESULT + 4, 0x20a);
        self.ram.w32(LIBMC_RESULT + 8, 0x20e);
        if self.ram.ri32(LIBMC_RESULT + 4) < 0x20a {
            self.f_1ebbd8(0x0020_b048);
            self.ram.w32(LIBMC_BOUND, 0);
            return (-0x78i32) as u32;
        }
        if self.ram.ri32(LIBMC_RESULT + 8) < 0x20e {
            self.f_1ebbd8(0x0020_b070);
            self.ram.w32(LIBMC_BOUND, 0);
            return (-0x79i32) as u32;
        }
        self.ram.r32(LIBMC_RESULT)
    }

    /// 0x1e44d8: sceMcOpen (port a0, slot a1, the name a2, mode a3): command 2, the result a handle or an error.
    pub(crate) fn f_1e44d8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let name = self.mc_name(a2);
        let r = self.card.open(a0, a1, &name, a3);
        self.libmc_issue(2, r)
    }

    /// 0x1e45c0: sceMcMkdir (port a0, slot a1, the name a2): sceMcOpen with mode 0x40, its command 0xb.
    pub(crate) fn f_1e45c0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let r = self.f_1e44d8(a0, a1, a2, 0x40);
        if r == 0 {
            self.ram.w32(LIBMC_CMD, 0xb);
        }
        r
    }

    /// 0x1e45f8: sceMcClose (the handle a0): command 3.
    pub(crate) fn f_1e45f8(&mut self, a0: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let r = self.card.close(a0);
        self.libmc_issue(3, r)
    }

    /// 0x1e47a8: sceMcRead (the handle a0, a2 bytes to a1): command 5, the bytes read (written to a1) or an error.
    pub(crate) fn f_1e47a8(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let r = match self.card.read(a0, a2) {
            Ok(bytes) => {
                self.ram.write(a1, &bytes);
                bytes.len() as i32
            }
            Err(e) => e,
        };
        self.libmc_issue(5, r)
    }

    /// 0x1e4880: sceMcWrite (the handle a0, a2 bytes from a1): command 6, the bytes written or an error.
    pub(crate) fn f_1e4880(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let bytes = self.ram.slice(a1, a2 as usize).to_vec();
        let r = self.card.write(a0, &bytes);
        self.libmc_issue(6, r)
    }

    /// 0x1e49c0: sceMcSync (a0 0 waits, 1 does not; the command's number to a1, its result to a2): -1 when no
    /// command runs, else 1 (the card answers at once): the command over (0x1f9f70 0), its result given.
    pub(crate) fn f_1e49c0(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let _ = a0;
        let cmd = self.ram.r32(LIBMC_CMD);
        if cmd == 0 {
            return u32::MAX;
        }
        if a1 != 0 {
            self.ram.w32(a1, cmd);
        }
        self.ram.w32(LIBMC_CMD, 0);
        if a2 != 0 {
            let r = self.ram.r32(LIBMC_RESULT);
            self.ram.w32(a2, r);
        }
        1
    }

    /// 0x1e4b00: sceMcGetInfo (port a0, slot a1; the card's type to a2, its free KB to a3, formatted to a4 when not
    /// 0): command 1, the result 0 (the same card), -1 (a card put in) or below -10 (none).
    pub(crate) fn f_1e4b00(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let (r, kind, free, format) = self.card.info(a0, a1);
        if a2 != 0 {
            self.ram.w32(a2, kind);
        }
        if a3 != 0 {
            self.ram.w32(a3, free);
        }
        if a4 != 0 {
            self.ram.w32(a4, format);
        }
        self.libmc_issue(1, r)
    }

    /// 0x1e4c38: sceMcGetDir (port a0, slot a1, the name or pattern a2, mode a3, at most a4 entries to the table a5,
    /// 64 bytes each (sceMcTblGetDir: the dates, +0x10 the size, +0x14 the attributes, +0x20 the name)): command 0xd,
    /// the entries' count or an error.
    pub(crate) fn f_1e4c38(&mut self, a0: u32, a1: u32, a2: u32, a3: u32, a4: u32, a5: u32) -> u32 {
        let _ = a3;
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let name = self.mc_name(a2);
        let r = match self.card.get_dir(a0, a1, &name, a4) {
            Ok(entries) => {
                for (k, e) in entries.iter().enumerate() {
                    let at = a5 + 0x40 * k as u32;
                    self.ram.fill(at, 0, 0x40);
                    self.ram.w32(at + 0x10, e.size);
                    self.ram.w16(at + 0x14, if e.dir { 0x8427 } else { 0x8497 });
                    let n = e.name.as_bytes();
                    self.ram.write(at + 0x20, &n[..n.len().min(31)]);
                }
                entries.len() as i32
            }
            Err(e) => e,
        };
        self.libmc_issue(0xd, r)
    }

    /// 0x1e4da8: sceMcChdir (port a0, slot a1, the directory a2; the directory current before to a3 when not 0):
    /// command 0xc, the result 0 or -4 (none).
    pub(crate) fn f_1e4da8(&mut self, a0: u32, a1: u32, a2: u32, a3: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let name = self.mc_name(a2);
        let (r, old) = self.card.chdir(a0, a1, &name);
        if a3 != 0 {
            let b = old.as_bytes();
            let n = b.len().min(0x3ff);
            self.ram.write(a3, &b[..n]);
            self.ram.w8(a3 + n as u32, 0);
        }
        self.libmc_issue(0xc, r)
    }

    /// 0x1e4e90: sceMcFormat (port a0, slot a1): command 0x10.
    pub(crate) fn f_1e4e90(&mut self, a0: u32, a1: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let r = self.card.format(a0, a1);
        self.libmc_issue(0x10, r)
    }

    /// 0x1e4f20: sceMcDelete (port a0, slot a1, the name a2): command 0xf.
    pub(crate) fn f_1e4f20(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let name = self.mc_name(a2);
        let r = self.card.delete(a0, a1, &name);
        self.libmc_issue(0xf, r)
    }

    /// 0x1e4ff8: sceMcFlush (the handle a0): command 10.
    pub(crate) fn f_1e4ff8(&mut self, a0: u32) -> u32 {
        if let Some(r) = self.libmc_refused() {
            return r;
        }
        let r = self.card.flush(a0);
        self.libmc_issue(10, r)
    }
}
