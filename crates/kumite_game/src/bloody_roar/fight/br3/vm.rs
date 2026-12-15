//! The PS2 game's script VM (engine addition): its scripts (`*.SEQ`) run by threads of byte code, each script a task
//! (`run_script`), stepped once a frame by `step_script` (the game's scheduler), its instructions run by `exec`.
//!
//! State: in the RAM (the VM block V and its threads, the scripts' data)
//!
//! A script file starts with [threads, work words, stack words, …] then its code. Its task data (0x2c bytes): state
//! (0xf0 = ending), the caller's word, then the VM context C: C+0 total words, +4 count = threads + 1, +8 work words,
//! +0xc stack words, +0x10 V (the block of count × 0x60 bytes, then the work area, then the stacks), +0x14 the work
//! area, +0x18 the stacks, +0x1c, +0x20 the script's data, +0x24 the script's base. V's thread block k (0x60 bytes): r0
//! (also the wait timer, 8.8 fixed) .. r19, +0x50 the loop counter, +0x54 the last result, +0x58 ip, +0x5c sp; +4
//! the thread's per-frame hook. Block 0 is V's own header and the globals g0..g23 (g20 = V+0x50 the work area,
//! V+0x5c the code base jumps are relative to): +4 the running thread (its high half negative in an event or a
//! hook), +8 flags, +0xc the event, +0x10 the event mask, +0x14 the event code, +0x1c the frame count, +0x20/24/28
//! the timers, +0x2c the speed (0x100 = a thread's wait counts down 1 a frame), +0x34 the task.
//!
//! Operands (`operand1`, `operand2`) are addresses: a thread register, a global, a system variable or an immediate in
//! the code (0x30..0x3f), `[r + word]` (0x40|r), `[r + r(u16) + i16]` (0x80|r).

use super::heap;
use super::ram_map::{SYSTEM_VARIABLES, UPDATE_SCRIPT};
use super::task;
use super::Machine;

/// A thread's block's offsets.
pub const T_LOOP: u32 = 0x50;
pub const T_RESULT: u32 = 0x54;
pub const T_IP: u32 = 0x58;
pub const T_SP: u32 = 0x5c;
pub const T_R19: u32 = 0x4c;
pub const THREAD: u32 = 0x60;
/// The most instructions a thread runs in a frame before the port calls it a runaway (the game has no limit).
const RUN_LIMIT: u32 = 200_000;

/// V's header's offsets.
const V_RUNNING: u32 = 4;
const V_FLAGS: u32 = 8;
const V_EVENT: u32 = 0xc;
const V_MASK: u32 = 0x10;
const V_EVENT_CODE: u32 = 0x14;
const V_FRAME: u32 = 0x1c;
const V_SPEED: u32 = 0x2c;
const V_TASK: u32 = 0x34;
const V_CODE_BASE: u32 = 0x5c;

impl Machine {
    fn v(&self, ctx: u32) -> u32 {
        self.ram.r32(ctx + 0x10)
    }

    /// Loads `<name>.seq` and starts it as a task of priority `prio`, the caller's word `word` kept in it: the task's
    /// data address, 0 when the file is missing or memory is short.
    pub fn run_script(&mut self, name: &str, prio: i32, word: u32) -> u32 {
        self.run_script_in(name, prio, word, false)
    }

    /// `run_script`, the task at the front of its bucket when `front` (ahead of the bucket's other tasks).
    pub fn run_script_in(&mut self, name: &str, prio: i32, word: u32, front: bool) -> u32 {
        let file = format!("{name}.seq");
        let Some(data) = self.load_file(&file) else {
            log::warn!("br3: script {file} missing");
            return 0;
        };
        let t = if front { task::create_front(&mut self.ram, prio, UPDATE_SCRIPT, 0x2c) } else { task::create(&mut self.ram, prio, UPDATE_SCRIPT, 0x2c) };
        if t == 0 {
            heap::free(&mut self.ram, data);
            return 0;
        }
        self.ram.w32(t, 0);
        self.ram.w32(t + 4, word);
        self.init_script(t, data, data, 0);
        log::debug!("br3: script {name} started: task {t:#x}, VM {:#x}", t + 8);
        if std::env::var("OKB_BR3SCRIPTS").is_ok() {
            log::info!("br3: script {name} started (word {word:#x})");
        }
        t
    }

    /// A script task's VM over the script at `data` (its header at `data + offset`): the block, the threads' stacks,
    /// thread 1 at the code after the header.
    pub fn init_script(&mut self, t: u32, data: u32, base: u32, offset: u32) {
        self.ram.w32(t + 0x28, data);
        self.ram.w32(t + 0x24, base);
        let h = data + offset;
        let (threads, work, stack) = (self.ram.ri32(h), self.ram.ri32(h + 4), self.ram.ri32(h + 8));
        let ctx = t + 8;
        let count = threads + 1;
        self.ram.wi32(ctx + 4, count);
        self.ram.wi32(ctx + 8, work);
        self.ram.wi32(ctx + 0xc, stack);
        let words = count * 0x18 + work + threads * stack;
        self.ram.wi32(ctx, words);
        let v = heap::alloc(&mut self.ram, (words * 4) as u32);
        self.ram.w32(ctx + 0x10, v);
        let area = v + count as u32 * THREAD;
        self.ram.w32(ctx + 0x14, area);
        self.ram.w32(ctx + 0x18, area + work as u32 * 4);
        self.ram.fill(v, 0, (words * 4) as usize);
        for k in 1..count {
            let sp = (count - k) * stack * 4 + self.ram.ri32(ctx + 0x18);
            self.ram.wi32(v + k as u32 * THREAD + T_SP, sp);
        }
        for i in 0..0x17 {
            self.ram.w32(v + 4 * i, 0);
        }
        self.ram.w32(v + V_TASK, t);
        for (k, o) in (0x3c..=0x5c).step_by(4).enumerate() {
            let w = self.ram.r32(t + 8 + 4 * k as u32);
            self.ram.w32(v + o, w);
        }
        self.ram.w32(v + V_SPEED, 0x100);
        self.ram.w32(v + THREAD + T_IP, h + 16);
    }

    /// A script task's frame (`msg` 0): its VM stepped, the task ended when no thread is left.
    pub fn update_script_task(&mut self, t: u32, msg: u32) -> bool {
        let ctx = t + 8;
        if msg != 0 {
            self.script_message(ctx, msg);
            if msg & 1 == 0 {
                return msg & 0x200 != 0;
            }
            // the end (bit 1): the script ends unless its flag 8 keeps it
            if self.ram.r32(self.v(ctx) + V_FLAGS) & 8 == 0 {
                self.ram.w32(t, 0xf0);
            }
            return true;
        }
        if self.ram.r32(t) != 0xf0 {
            if self.step_script(ctx) == 0 {
                self.ram.w32(t, 0xf0);
            }
            if self.ram.r32(t) != 0xf0 {
                return false;
            }
        }
        self.script_exit_event(ctx);
        self.free_script(ctx);
        task::remove(&mut self.ram, t);
        false
    }

    /// A message to the script (its event 0x100 when the script's mask has it: the event code run with the message
    /// at V+0x18).
    fn script_message(&mut self, ctx: u32, msg: u32) {
        let v = self.v(ctx);
        self.ram.w32(v + 0x18, msg);
        self.ram.w32(v + V_EVENT, 0);
        if self.ram.r32(v + V_MASK) & 0x100 != 0 {
            self.ram.w32(v + V_EVENT, 0x100);
            let running = self.ram.r32(v + V_RUNNING);
            self.ram.w32(v + V_RUNNING, 0xfffd_0001);
            let code = self.ram.r32(v + V_EVENT_CODE);
            if code != 0 {
                self.run_code(ctx, v + THREAD, code);
                let v = self.v(ctx);
                self.ram.w32(v + V_RUNNING, running);
            }
        }
    }

    /// The exit event (mask 0x200) before a script ends.
    fn script_exit_event(&mut self, ctx: u32) {
        let v = self.v(ctx);
        self.ram.w32(v + V_EVENT, 0);
        if self.ram.r32(v + V_MASK) & 0x200 != 0 {
            self.ram.w32(v + V_EVENT, 0x200);
            self.ram.w32(v + V_RUNNING, 0xfffc_0001);
            let code = self.ram.r32(v + V_EVENT_CODE);
            if code != 0 {
                self.run_code(ctx, v + THREAD, code);
            }
        }
    }

    /// The script's memory given back: its file and its VM block.
    fn free_script(&mut self, ctx: u32) {
        let file = self.ram.r32(ctx + 0x1c);
        if file != 0 {
            heap::free(&mut self.ram, file);
            self.ram.w32(ctx + 0x1c, 0);
        }
        self.ram.w32(ctx + 0x20, 0);
        let v = self.ram.r32(ctx + 0x10);
        if v != 0 {
            heap::free(&mut self.ram, v);
            self.ram.w32(ctx + 0x10, 0);
        }
    }

    /// Runs instructions from `ip` for the thread block `regs` until one yields (returns 0).
    fn run_code(&mut self, ctx: u32, regs: u32, mut ip: u32) {
        let mut n = 0;
        while ip != 0 {
            ip = self.exec(ctx, regs, ip);
            n += 1;
            if n > RUN_LIMIT {
                self.runaway(ip);
                return;
            }
        }
    }

    /// A thread that ran `RUN_LIMIT` instructions without yielding (an instruction the port runs wrong): logged once
    /// per place, the thread left at it.
    fn runaway(&mut self, ip: u32) {
        let (op, sub) = (self.ram.r8(ip), self.ram.r8(ip + 1));
        *self.unported.entry((0xfd, op)).or_insert(0) += 1;
        log::warn!("br3 vm: no yield after {RUN_LIMIT} instructions, at op {op:02x}.{sub:02x}");
    }

    /// One frame of a script's VM (module header): the number of threads still running.
    pub fn step_script(&mut self, ctx: u32) -> u32 {
        let v = self.v(ctx);
        let mask = self.ram.r32(v + V_MASK);
        if mask != 0 {
            self.ram.w32(v + V_EVENT, 0);
            for (bit, timer) in [(0x400, 0x20), (0x800, 0x24), (0x1000, 0x28)] {
                if mask & bit != 0 {
                    let n = self.ram.ri32(v + timer) - 1;
                    self.ram.wi32(v + timer, n);
                    if n == 0 {
                        self.ram.w32(v + V_EVENT, bit);
                    }
                }
            }
            self.ram.w32(v + V_RUNNING, 0xffff_0001);
            let code = self.ram.r32(v + V_EVENT_CODE);
            if self.ram.r32(v + V_EVENT) != 0 && code != 0 {
                self.run_code(ctx, v + THREAD, code);
                self.ram.w32(self.v(ctx) + V_EVENT, 0);
            }
        }
        let v = self.v(ctx);
        let hook = self.ram.r32(v + THREAD + 4);
        if hook != 0 {
            self.ram.w32(v + V_RUNNING, 0xfffe_0001);
            self.run_code(ctx, v + THREAD, hook);
        }
        let count = self.ram.ri32(ctx + 4);
        let mut live = 0;
        let mut k = 1;
        while k < count {
            let v = self.v(ctx);
            let t = v + k as u32 * THREAD;
            let paused = self.ram.r32(v + V_FLAGS) & 1 != 0 && self.ram.r32(SYSTEM_VARIABLES[0xb]) != 0;
            if paused {
                live += 1;
            } else if self.ram.r32(t + T_IP) != 0 {
                let mut waiting = false;
                if self.ram.ri32(t) > 0 {
                    let w = self.ram.ri32(t) - self.ram.ri32(v + V_SPEED);
                    self.ram.wi32(t, w);
                    waiting = (if w < 0 { w + 0xff } else { w }) >> 8 > 0;
                }
                if waiting {
                    live += 1;
                } else {
                    self.ram.wi32(v + V_RUNNING, k);
                    let mut ip = self.ram.r32(t + T_IP);
                    let mut n = 0;
                    loop {
                        let next = self.exec(ctx, t, ip);
                        if next == 0 {
                            break;
                        }
                        ip = next;
                        self.ram.w32(t + T_IP, ip);
                        n += 1;
                        if n > RUN_LIMIT {
                            self.runaway(ip);
                            break;
                        }
                    }
                    if self.ram.r32(t + T_IP) != 0 {
                        live += 1;
                    }
                }
            }
            if k == 1 {
                k = 2;
                continue;
            }
            let hook = self.ram.r32(t + 4);
            if hook != 0 {
                self.ram.wi32(self.v(ctx) + V_RUNNING, k - 0x20000);
                self.run_code(ctx, t, hook);
            }
            k += 1;
        }
        let v = self.v(ctx);
        self.ram.w32(v + V_FRAME, self.ram.r32(v + V_FRAME).wrapping_add(1));
        live
    }

    /// The address a system variable or immediate operand names (descriptor `d` = 0x30..0x3f), and the pointer the
    /// decoding goes on from (an immediate: the word after `p`).
    fn system_operand(&self, d: u8, p: u32) -> (u32, u32) {
        match d {
            0x30..=0x3d => (SYSTEM_VARIABLES[(d - 0x30) as usize], p),
            _ => (p + 4, p + 4),
        }
    }

    /// The value of register or global `n` (n < 0x30), or the address of system variable / immediate `n`.
    fn base_value(&self, ctx: u32, regs: u32, n: u8, p: u32) -> u32 {
        match n {
            0..=0x17 => self.ram.r32(regs + 4 * n as u32),
            0x18..=0x2f => self.ram.r32(self.v(ctx) + 4 * (n as u32 - 0x18)),
            _ => self.system_operand(n, p).0,
        }
    }

    fn index_value(&self, ctx: u32, regs: u32, u: u16) -> u32 {
        if u < 0x18 {
            self.ram.r32(regs + 4 * u as u32)
        } else {
            self.ram.r32(self.v(ctx) + 4 * (u as u32 - 0x18))
        }
    }

    /// An operand whose descriptor is `d`, its extension words at `p` + 4: (its address, the next instruction).
    fn operand_at(&self, ctx: u32, regs: u32, d: u8, p: u32) -> (u32, u32) {
        if d & 0x40 != 0 {
            let base = self.base_value(ctx, regs, d & 0x3f, p + 4);
            (base.wrapping_add(self.ram.r32(p + 4)), p + 8)
        } else if d & 0x80 != 0 {
            let base = self.base_value(ctx, regs, d & 0x3f, p + 4);
            let idx = self.index_value(ctx, regs, self.ram.r16(p + 4));
            let off = self.ram.r16(p + 6) as i16 as i32 as u32;
            (idx.wrapping_add(off).wrapping_add(base), p + 8)
        } else if d < 0x18 {
            (regs + 4 * d as u32, p + 4)
        } else if d < 0x30 {
            (self.v(ctx) + 4 * d as u32 - 0x60, p + 4)
        } else {
            let (a, q) = self.system_operand(d, p);
            (a, q + 4)
        }
    }

    /// The one operand of the instruction at `ip` (descriptor in byte 3): (address, next instruction).
    pub fn operand1(&self, ctx: u32, regs: u32, ip: u32) -> (u32, u32) {
        self.operand_at(ctx, regs, self.ram.r8(ip + 3), ip)
    }

    /// The two operands of the instruction at `ip`: (a, b, next instruction). A's descriptor is byte 2; B's is byte 3,
    /// or byte 0 of the word after A's when A takes a word of its own (an extension, a system variable, an immediate).
    pub fn operand2(&self, ctx: u32, regs: u32, ip: u32) -> (u32, u32, u32) {
        let d = self.ram.r8(ip + 2);
        let (a, p) = if d & 0x40 != 0 {
            let base = self.base_value(ctx, regs, d & 0x3f, ip + 4);
            (base.wrapping_add(self.ram.r32(ip + 4)), ip + 8)
        } else if d & 0x80 != 0 {
            let base = self.base_value(ctx, regs, d & 0x3f, ip + 4);
            let idx = self.index_value(ctx, regs, self.ram.r16(ip + 4));
            let off = self.ram.r16(ip + 6) as i16 as i32 as u32;
            (idx.wrapping_add(off).wrapping_add(base), ip + 8)
        } else if d < 0x18 {
            (regs + 4 * d as u32, ip)
        } else if d < 0x30 {
            (self.v(ctx) + 4 * d as u32 - 0x60, ip)
        } else {
            let (a, q) = self.system_operand(d, ip);
            (a, q + 4)
        };
        let (b, next) = if p == ip { self.operand_at(ctx, regs, self.ram.r8(ip + 3), ip) } else { self.operand_at(ctx, regs, self.ram.r8(p), p) };
        (a, b, next)
    }

    /// The pointer after a word-aligned NUL-terminated string at `p`.
    pub fn after_string(&self, p: u32) -> u32 {
        let mut q = p;
        loop {
            let w = self.ram.r32(q);
            q += 4;
            if w & 0xff == 0 || w & 0xff00 == 0 || w & 0xff_0000 == 0 || w & 0xff00_0000 == 0 {
                return q;
            }
        }
    }

    pub(super) fn push(&mut self, regs: u32, w: u32) {
        if self.ram.r32(regs + T_SP) < 0x10_0000 {
            log::warn!("br3 vm: a push on the thread block {regs:#x} with no stack (ip {:#x})", self.ram.r32(regs + T_IP));
        }
        let sp = self.ram.r32(regs + T_SP).wrapping_sub(4);
        self.ram.w32(regs + T_SP, sp);
        self.ram.w32(sp, w);
    }

    pub(super) fn pop(&mut self, regs: u32) -> u32 {
        let sp = self.ram.r32(regs + T_SP);
        self.ram.w32(regs + T_SP, sp.wrapping_add(4));
        self.ram.r32(sp)
    }

    fn code_base(&self, ctx: u32) -> u32 {
        self.ram.r32(self.v(ctx) + V_CODE_BASE)
    }

    /// Thread `n`'s stack pointer reset (its stack's top).
    fn reset_stack(&mut self, ctx: u32, n: i32) {
        let (count, words, stacks) = (self.ram.ri32(ctx + 4), self.ram.ri32(ctx + 0xc), self.ram.ri32(ctx + 0x18));
        let v = self.v(ctx);
        self.ram.wi32(v + n as u32 * THREAD + T_SP, (count - n) * words * 4 + stacks);
    }

    /// Runs the instruction at `ip` for the thread block `regs`: the next instruction, 0 when the thread yields.
    pub fn exec(&mut self, ctx: u32, regs: u32, ip: u32) -> u32 {
        let (op, sub) = (self.ram.r8(ip), self.ram.r8(ip + 1));
        self.recent[self.recent_at] = (ctx, ip, op, sub);
        self.recent_at = (self.recent_at + 1) % self.recent.len();
        if self.trace > 0 {
            self.trace -= 1;
            let base = self.ram.r32(ctx + 0x20);
            log::info!("br3 trace: vm {:#x} thread {:#x} @{:06x} {op:02x}.{sub:02x}", ctx, (regs - self.v(ctx)) / THREAD, ip.wrapping_sub(base));
        }
        let r = match op {
            0x00 => self.op_thread(ctx, regs, ip, sub),
            0x01 => self.op_flow(ctx, regs, ip, sub),
            0x02 => self.op_script(ctx, regs, ip, sub),
            0x03 => self.op_move(ctx, regs, ip, sub),
            0x04 => self.op_int(ctx, regs, ip, sub),
            _ => self.exec_more(ctx, regs, ip, op, sub),
        };
        match r {
            Some(next) => next,
            None => self.skip_unported(ip, op, sub),
        }
    }

    /// An instruction the port does not run yet: counted, and skipped by its encoded length (none known: the thread
    /// stops).
    fn skip_unported(&mut self, ip: u32, op: u8, sub: u8) -> u32 {
        *self.unported.entry((op, sub)).or_insert(0) += 1;
        if op > 0x2c && self.unported[&(op, sub)] == 1 {
            let k = self.recent_at;
            let last: Vec<String> =
                (0..self.recent.len()).map(|i| self.recent[(k + i) % self.recent.len()]).filter(|r| r.0 != 0).map(|(c, a, o, s)| format!("{c:#x}@{a:#x} {o:02x}.{s:02x}")).collect();
            log::warn!("br3 vm: no such op {op:02x}.{sub:02x} at {ip:#x}; before: {}", last.join(", "));
        }
        match self.insn_len(ip) {
            Some(n) => ip + n,
            None => {
                log::warn!("br3 vm: op {op:02x}.{sub:02x} has no known length: the thread stops");
                0
            }
        }
    }

    /// The encoded length of the instruction at `ip` (`op_layout`).
    pub fn insn_len(&self, ip: u32) -> Option<u32> {
        let (op, sub) = (self.ram.r8(ip), self.ram.r8(ip + 1));
        let spec = super::op_layout::LAYOUTS.iter().find(|e| e.0 == op && e.1 == sub)?.2;
        let mut p = ip;
        for tok in spec.split_whitespace() {
            match tok {
                "D1" => p = self.operand_len1(p),
                "D2" => p = self.operand_len2(p),
                "W" => p += 4,
                "S" => {
                    if p == ip {
                        p += 4;
                    }
                    p = self.after_string(p);
                }
                "TBL8" => p = ip + 4 + 8 * self.ram.r8(ip + 2) as u32,
                f if f.starts_with('F') => p = ip + f[1..].parse::<u32>().ok()?,
                _ => return None,
            }
        }
        Some(p.max(ip + 4) - ip)
    }

    fn ext_words(d: u8) -> u32 {
        if d & 0xc0 != 0 || d == 0x3e || d == 0x3f {
            1
        } else {
            0
        }
    }

    fn operand_len1(&self, p: u32) -> u32 {
        p + 4 + 4 * Self::ext_words(self.ram.r8(p + 3))
    }

    fn operand_len2(&self, p: u32) -> u32 {
        let a = self.ram.r8(p + 2);
        if a & 0xc0 != 0 || a >= 0x30 {
            let q = p + 4 + 4 * Self::ext_words(a);
            q + 4 + 4 * Self::ext_words(self.ram.r8(q))
        } else {
            p + 4 + 4 * Self::ext_words(self.ram.r8(p + 3))
        }
    }

    // ---- op 00: threads

    fn op_thread(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // halt here: the thread stays where it is
            0 => 0,
            // the thread ends
            1 => {
                self.ram.w32(regs + T_IP, 0);
                0
            }
            // every thread but the system one ends, their hooks too
            2 => {
                let count = self.ram.ri32(ctx + 4);
                let v = self.v(ctx);
                for k in 1..count.max(1) {
                    self.ram.w32(v + k as u32 * THREAD + T_IP, 0);
                    self.ram.w32(v + k as u32 * THREAD + 4, 0);
                }
                0
            }
            // the script's break: the place printed (0x14a080), the debugger's stop and go when the script prints to
            // a file, then the program's breakpoint (`break 1`, nothing for the port) and on
            3 => {
                log::debug!("br3 vm: script break at {ip:#x}");
                let buf = self.libc_frame_enter(0x100);
                self.f_1ebd30(buf, 0x001f_f6f8, [ctx, regs, ip, 0, 0, 0]);
                self.f_14a080(ctx, buf);
                if self.ram.ri32(self.v(ctx) + 0x30) > 0 {
                    self.f_14a100(ctx, 0);
                    self.f_14a108(ctx, u32::MAX);
                }
                self.libc_frame_leave(buf, 0x100);
                ip + 4
            }
            // a debug print of the string after the instruction
            4 => {
                self.f_14a080(ctx, ip + 4);
                self.after_string(ip + 4)
            }
            // the debugger's stop / go
            5 => {
                self.f_14a100(ctx, 0);
                ip + 4
            }
            6 => {
                self.f_14a108(ctx, u32::MAX);
                ip + 4
            }
            // the pause flag cleared, the system stack reset
            7 => {
                let v = self.v(ctx);
                self.ram.w32(v + V_FLAGS, self.ram.r32(v + V_FLAGS) & !0x10);
                self.ram.w32(v + V_CODE_BASE, self.ram.r32(ctx + 0x20));
                ip + 4
            }
            _ => return None,
        })
    }

    // ---- op 01: control flow

    fn hook_context(&self, ctx: u32) -> bool {
        let s = self.ram.r16(self.v(ctx) + 6) as i16;
        s < 0 && s > -5
    }

    fn op_flow(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let result = self.ram.ri32(regs + T_RESULT);
        let word = self.ram.r32(ip + 4);
        let base = self.code_base(ctx);
        let jump = |m: &Self| m.ram.r32(ip + 4).wrapping_add(m.code_base(ctx));
        Some(match sub {
            // wait n frames (not in an event or a hook)
            0 | 1 => {
                let (n, next) = if sub == 0 {
                    (self.ram.r16(ip + 2) as u32, ip + 4)
                } else {
                    let (a, next) = self.operand1(ctx, regs, ip);
                    (self.ram.r32(a), next)
                };
                if self.hook_context(ctx) {
                    return Some(0);
                }
                self.ram.w32(regs, n.wrapping_mul(0x100).wrapping_add(self.ram.r32(regs)));
                self.ram.w32(regs + T_IP, next);
                0
            }
            // start thread n at a target
            2 | 3 => {
                let (n, target, next) = if sub == 2 {
                    (self.ram.r16(ip + 2) as i16 as i32, word, ip + 8)
                } else {
                    let (a, p) = self.operand1(ctx, regs, ip);
                    (self.ram.ri32(a), self.ram.r32(p), p + 4)
                };
                let v = self.v(ctx);
                let t = v + (n as u32).wrapping_mul(THREAD);
                self.ram.w32(t + T_IP, target.wrapping_add(base));
                self.ram.w32(t, 0);
                let running = self.ram.r32(v + V_RUNNING);
                let hi = (running as i32) >> 16;
                if hi < 0 && hi > -5 {
                    if (running & 0xffff) as i32 == n {
                        return Some(next);
                    }
                    self.reset_stack(ctx, n);
                    return Some(next);
                }
                self.reset_stack(ctx, n);
                if self.ram.r16(self.v(ctx) + V_RUNNING) as i32 == n {
                    return Some(self.ram.r32(t + T_IP));
                }
                next
            }
            // stop thread n
            4 => {
                let n = self.ram.r16(ip + 2) as i16 as i32;
                self.ram.w32(self.v(ctx) + (n as u32).wrapping_mul(THREAD) + T_IP, 0);
                ip + 4
            }
            5 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let n = self.ram.r32(a);
                self.ram.w32(self.v(ctx) + n.wrapping_mul(THREAD) + T_IP, 0);
                next
            }
            // wait for thread n to end
            6 => {
                let n = self.ram.r16(ip + 2) as i16 as i32;
                if self.ram.r32(self.v(ctx) + (n as u32).wrapping_mul(THREAD) + T_IP) == 0 {
                    ip + 4
                } else {
                    0
                }
            }
            7 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let n = self.ram.r32(a);
                if self.ram.r32(self.v(ctx) + n.wrapping_mul(THREAD) + T_IP) == 0 {
                    next
                } else {
                    0
                }
            }
            0x32 => jump(self),
            // conditional jumps on the last result (jump when the test holds)
            0x33..=0x3a => {
                let take = match sub {
                    0x33 => result == 0,
                    0x34 => result != 0,
                    0x35 => result >= 1,
                    0x36 | 0x3a => result >= 0,
                    0x37 | 0x39 => result < 0,
                    _ => result <= 0,
                };
                if take {
                    jump(self)
                } else {
                    ip + 8
                }
            }
            // count down the loop counter: jump back while it is not 0
            0x3b => {
                let c = self.ram.ri32(regs + T_LOOP);
                if c >= 0 {
                    self.ram.wi32(regs + T_LOOP, c - 1);
                    if c - 1 == 0 {
                        return Some(ip + 8);
                    }
                }
                jump(self)
            }
            // calls (conditional on the last result)
            0x3c..=0x44 => {
                let take = match sub {
                    0x3c => true,
                    0x3d => result == 0,
                    0x3e => result != 0,
                    0x3f => result >= 1,
                    0x40 | 0x44 => result >= 0,
                    0x41 | 0x43 => result < 0,
                    _ => result <= 0,
                };
                if !take {
                    return Some(ip + 8);
                }
                self.push(regs, ip + 8);
                jump(self)
            }
            // returns (conditional)
            0x45..=0x4d => {
                let take = match sub {
                    0x45 => true,
                    0x46 => result == 0,
                    0x47 => result != 0,
                    0x48 => result >= 1,
                    0x49 | 0x4d => result >= 0,
                    0x4b => result <= 0,
                    _ => result < 0,
                };
                if !take {
                    return Some(ip + 4);
                }
                self.pop(regs)
            }
            // a counted loop: the counter set, the loop's start pushed
            0x4e => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.ram.w32(regs + T_LOOP, self.ram.r32(a));
                self.push(regs, next + 4);
                next
            }
            0x4f => {
                let c = self.ram.ri32(regs + T_LOOP);
                if c >= 0 {
                    self.ram.wi32(regs + T_LOOP, c - 1);
                    if c - 1 == 0 {
                        return Some(ip + 4);
                    }
                }
                self.pop(regs)
            }
            // switch / switch-call on a value: [count, targets…]
            0x50 | 0x51 => {
                let (a, table) = self.operand1(ctx, regs, ip);
                let i = self.ram.ri32(a);
                let n = self.ram.ri32(table);
                let entries = table + 4;
                let after = entries + 4 * n.max(0) as u32;
                if i < 0 || i >= n || self.ram.r32(entries + 4 * i as u32) == 0 {
                    return Some(after);
                }
                if sub == 0x51 {
                    self.push(regs, after);
                }
                self.ram.r32(entries + 4 * i as u32).wrapping_add(base)
            }
            _ => return None,
        })
    }

    // ---- op 02: scripts and tasks

    fn op_script(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            // a script at an offset of this one's file (the word after the operands): priority, the caller's word;
            // 0 at the front of its bucket, 1 at its end
            0 | 1 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let offset = self.ram.r32(p);
                let (prio, word) = (self.ram.ri32(a), self.ram.r32(b));
                let data = self.ram.r32(ctx + 0x20);
                let t = if sub == 0 { task::create_front(&mut self.ram, prio, UPDATE_SCRIPT, 0x2c) } else { task::create(&mut self.ram, prio, UPDATE_SCRIPT, 0x2c) };
                if t != 0 {
                    self.ram.w32(t, 0);
                    self.ram.w32(t + 4, word);
                    self.init_script(t, data, 0, offset);
                }
                self.ram.w32(regs + T_R19, t);
                self.ram.w32(regs + T_RESULT, t);
                p + 4
            }
            // run the script named inline: priority, the caller's word (2 at the front of its bucket)
            2 | 3 => {
                let (a, b, p) = self.operand2(ctx, regs, ip);
                let name = self.ram.cstr(p);
                let (prio, word) = (self.ram.ri32(a), self.ram.r32(b));
                let t = self.run_script_in(&name, prio, word, sub == 2);
                self.ram.w32(regs + T_R19, t);
                self.ram.w32(regs + T_RESULT, t);
                self.after_string(p)
            }
            // the same with the name's address in a, the priority in b, the caller's word popped
            4 | 5 => {
                let sp = self.ram.r32(regs + T_SP);
                let word = self.ram.r32(sp);
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let name = self.ram.cstr(self.ram.r32(a));
                let prio = self.ram.ri32(b);
                let t = self.run_script_in(&name, prio, word, sub == 4);
                self.ram.w32(regs + T_R19, t);
                self.ram.w32(regs + T_RESULT, t);
                self.ram.w32(regs + T_SP, sp + 4);
                next
            }
            // messages: to every task, one task's update, to every task until n took it, the count of takers, to one
            // task
            6 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                self.tasks_message(self.ram.r32(a));
                next
            }
            7 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let t = self.ram.r32(a);
                self.task_update(t, 0);
                next
            }
            0xc => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (msg, n) = (self.ram.r32(a), self.ram.ri32(b));
                self.tasks_message_until(msg, n);
                next
            }
            0xd => {
                self.message_taken();
                ip + 4
            }
            0xe => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (t, msg) = (self.ram.r32(a), self.ram.r32(b));
                self.task_update(t, msg);
                next
            }
            // a task's fields
            8 | 9 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let w = self.ram.r32(self.ram.r32(a) + if sub == 8 { 0x18 } else { 0x34 });
                self.ram.w32(regs + T_R19, w);
                self.ram.w32(regs + T_RESULT, w);
                next
            }
            0xa | 0xb => {
                let v = self.v(ctx);
                let w = if sub == 0xa { self.ram.r32(v + V_TASK) } else { v };
                self.ram.w32(regs + T_R19, w);
                self.ram.w32(regs + T_RESULT, w);
                ip + 4
            }
            _ => return None,
        })
    }

    // ---- op 03: moves and the stack

    fn op_move(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        Some(match sub {
            0..=2 => {
                let (a, b, next) = self.operand2(ctx, regs, ip);
                let (va, vb) = (self.ram.r32(a), self.ram.r32(b));
                match sub {
                    0 => self.ram.w32(a, vb),
                    1 => self.ram.w32(b, va),
                    _ => {
                        self.ram.w32(a, vb);
                        self.ram.w32(b, va);
                    }
                }
                next
            }
            3 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let w = self.ram.r32(a);
                self.push(regs, w);
                next
            }
            4 => {
                let (a, next) = self.operand1(ctx, regs, ip);
                let w = self.pop(regs);
                self.ram.w32(a, w);
                self.ram.w32(regs + T_RESULT, w);
                next
            }
            _ => return None,
        })
    }

    // ---- op 04: integer arithmetic

    fn op_int(&mut self, ctx: u32, regs: u32, ip: u32, sub: u8) -> Option<u32> {
        let one = matches!(sub, 0 | 5 | 6);
        let (a, b, next) = if one {
            let (a, n) = self.operand1(ctx, regs, ip);
            (a, a, n)
        } else {
            self.operand2(ctx, regs, ip)
        };
        let (x, y) = (self.ram.ri32(a), self.ram.ri32(b));
        let set = |m: &mut Self, v: i32| {
            m.ram.wi32(a, v);
            m.ram.wi32(regs + T_RESULT, v);
        };
        match sub {
            // a debug print of the operand
            0 => {}
            // int → float
            1 => self.ram.wf32(a, y as f32),
            2 => set(self, y),
            3 => self.ram.wi32(regs + T_RESULT, x & y),
            4 => set(self, x & !y),
            5 => set(self, x.wrapping_add(1)),
            6 => set(self, x.wrapping_sub(1)),
            7 => set(self, x.wrapping_add(y)),
            8 => set(self, x.wrapping_sub(y)),
            9 => set(self, x.wrapping_mul(y)),
            0xa => set(self, if y == 0 { 0 } else { x.wrapping_div(y) }),
            0xb => set(self, x.wrapping_shl(y as u32 & 0x1f)),
            0xc => set(self, x.wrapping_shr(y as u32 & 0x1f)),
            0xd => set(self, x & y),
            0xe => set(self, x | y),
            0xf => set(self, x ^ y),
            0x10 => set(self, !y),
            0x11 => self.ram.wi32(regs + T_RESULT, x.wrapping_sub(y)),
            0x12 => set(self, y.wrapping_neg()),
            0x13 => set(self, y as i16 as i32),
            // clamp a to [b, the stack's top] (popped)
            0x14 => {
                let top = self.pop(regs) as i32;
                let v = if x < y {
                    y
                } else if top < x {
                    top
                } else {
                    x
                };
                set(self, v);
            }
            // a random value in [b, the stack's top) (popped)
            0x15 => {
                let top = self.pop(regs) as i32;
                let r = (self.rand() & 0x7fff) as i32;
                let t = (top.wrapping_sub(y)).wrapping_mul(r);
                let t = if t < 0 { t + 0x7fff } else { t };
                set(self, (t >> 15).wrapping_add(y));
            }
            _ => return None,
        }
        Some(next)
    }

    /// The C library's random number (its LCG, its state in the game's memory).
    pub fn rand(&mut self) -> u32 {
        let st = self.ram.r32(super::ram_map::LIBC_STATE_PTR) + 0x58;
        let v = self.ram.r32(st).wrapping_mul(0x41c6_4e6d).wrapping_add(0x3039);
        self.ram.w32(st, v);
        v & 0x7fff_ffff
    }
}
