//! The PS2 game's code ported by address (engine addition, `prog`): functions the third porting wave needed.
//!
//! The effect objects (task update 0x190aa8): an effect task runs a stream of commands (words at +0xd0, each the
//! index of a command function in the table at 0x1f7510 that gets the object; a command giving non-zero ends the
//! frame's run), keeps a list of per-frame animators (0x190eec: vector / float slides, accelerations, blinks, spins,
//! the trail ribbons 0x1a7dfc / 0x1a891c) and frees its buffers when it ends. The table's commands 0..7 are here
//! (0x191f2c ..), the others (0x196dc8 ..) are reached through the dispatcher by their addresses.
//!
//! Functions here that hand the address of a stack buffer to another function keep that buffer in the game's RAM, on
//! a stack of this file's own (`frame_enter` / `frame_leave`, the same stack as `b13b`'s) near the top of RAM.
//! The ribbons' GS packets (0x1a7f74, 0x1a8c3c) are ported as their effect on the GS (GFX.md): the registers in
//! `gs_regs` and the triangle strip in the draw list; the packet bookkeeping has no effect for the engine.
//!
//! State: none (the game's memory)

#![allow(clippy::collapsible_if, clippy::collapsible_else_if, clippy::collapsible_match, clippy::needless_return, clippy::too_many_arguments)]

use super::super::draw::{Draw2d, TexRef};
use super::super::ram::Ram;
use super::super::Machine;
use super::ps2_div;

/// The word holding the stack pointer of the stack buffers (0: not used yet, the stack starts at `STACK_TOP`).
const STACK_PTR: u32 = 0x01ff_fff0;
/// The top of the stack buffers (the program's stack is the last MiB of RAM).
const STACK_TOP: u32 = 0x01ff_f000;

/// The pause state (a signed half word): the animators stand still while it is not 0.
const PAUSE: u32 = 0x001f_4058;
/// The effect commands' function table.
const CMD_TABLE: u32 = 0x001f_7510;
/// The pool the effects' buffers come from.
const POOL: u32 = 0x001f_4e78;
/// The camera's view x projection matrix (0x17ac78's).
const VIEW_PROJECTION: u32 = 0x001f_4590;
/// The camera's direction (the ribbons are turned to face it).
const CAMERA_DIR: u32 = 0x001f_4510;
/// 2^-31: rand() (0..2^31) made 0..1.
const RAND_SCALE: f32 = 4.656_613e-10;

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

/// VU0's xyzw sum (VADD.xyzw).
fn vadd(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}

/// VU0's xyzw difference (VSUB.xyzw).
fn vsub(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

/// VU0's xyzw by a scalar (VMULx.xyzw / VMULq.xyzw).
fn vscale(a: [f32; 4], s: f32) -> [f32; 4] {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s]
}

/// VU0's xyz by a scalar, w kept (VMULx.xyz).
fn vscale3(a: [f32; 4], s: f32) -> [f32; 4] {
    [a[0] * s, a[1] * s, a[2] * s, a[3]]
}

/// The length of xyz (VMUL.xyz, VADDy.x, VADDz.x, VSQRT).
fn vlen(v: [f32; 4]) -> f32 {
    let x = v[0] * v[0] + v[1] * v[1];
    (x + v[2] * v[2]).sqrt()
}

/// The program's VU0 normalize: xyz times 1 / length (VDIV), w 0.
fn vnorm(v: [f32; 4]) -> [f32; 4] {
    let q = ps2_div(1.0, vlen(v));
    [v[0] * q, v[1] * q, v[2] * q, 0.0]
}

/// VU0's cross product a x b (VOPMULA.xyz / VOPMSUB.xyz), w 0 (VSUB.w).
fn vcross(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[1] * b[2] - b[1] * a[2], a[2] * b[0] - b[2] * a[0], a[0] * b[1] - b[0] * a[1], 0.0]
}

/// VFTOI0: the four floats truncated to integers.
fn vftoi0(v: [f32; 4]) -> [i32; 4] {
    v.map(|x| x as i32)
}

impl Machine {
    /// A quad word (lq / lqc2: the address's low 4 bits ignored) as four floats.
    fn w3a_lq(&self, a: u32) -> [f32; 4] {
        self.ram.rv4(a & !0xf)
    }

    /// A quad word stored (sq / sqc2).
    fn w3a_sq(&mut self, a: u32, v: [f32; 4]) {
        self.ram.wv4(a & !0xf, v);
    }

    /// A quad word copied (lq / sq).
    fn w3a_copy(&mut self, dst: u32, src: u32) {
        self.ram.copy(dst & !0xf, src & !0xf, 16);
    }

    /// A node unlinked from its list (the node: +4 its previous, +8 its next; the previous's next and the next's
    /// previous made each other).
    fn w3a_unlink(&mut self, node: u32) {
        let prev = self.ram.r32(node + 4);
        let next = self.ram.r32(node + 8);
        self.ram.w32(prev.wrapping_add(8), next);
        self.ram.w32(next.wrapping_add(4), prev);
    }

    /// The program's random float: rand() x `range` x 2^-31 + `base`.
    fn w3a_rand_f(&mut self, range: f32, base: f32) -> f32 {
        let r = self.f_1ebc38() as i32 as f32;
        r * range * RAND_SCALE + base
    }

    /// A random direction: three random components in -256..256 normalised (w 0), at `sp` (its w first set to 1).
    fn w3a_rand_dir(&mut self, sp: u32) -> [f32; 4] {
        let x = self.w3a_rand_f(512.0, -256.0);
        self.ram.wf32(sp, x);
        let y = self.w3a_rand_f(512.0, -256.0);
        self.ram.wf32(sp + 4, y);
        let z = self.w3a_rand_f(512.0, -256.0);
        self.ram.wf32(sp + 8, z);
        self.ram.wf32(sp + 0xc, 1.0);
        let v = vnorm(self.w3a_lq(sp));
        self.w3a_sq(sp, v);
        v
    }

    /// An effect command (a function of the table at 0x1f7510) run for the object `o` (+0xd0 just past its index
    /// word): its result (non-zero ends the run); when the address is no ported function it is counted as not
    /// ported, +0xd0 is put back on its index word and the result is 1.
    fn w3a_cmd(&mut self, f: u32, o: u32) -> u32 {
        match self.prog_call(f, [o, 0, 0, 0, 0, 0, 0, 0], [0.0; 8]) {
            Some(v) => v,
            None => {
                // not ported: the stream is left at this command (its operands not consumed, so that the next
                // frame does not read them as commands) and the run ends
                self.not_ported(f);
                let d = self.ram.r32(o + 0xd0).wrapping_sub(4);
                self.ram.w32(o + 0xd0, d);
                1
            }
        }
    }

    /// The object's commands run from +0xd0 until one gives non-zero (each word the index of its function in the
    /// table at 0x1f7510; +0xd0 advanced past the word before the call).
    fn w3a_run(&mut self, o: u32) {
        loop {
            let p = self.ram.r32(o + 0xd0);
            let i = self.ram.r32(p);
            self.ram.w32(o + 0xd0, p.wrapping_add(4));
            let f = self.ram.r32(CMD_TABLE.wrapping_add(i << 2));
            if self.w3a_cmd(f, o) != 0 {
                break;
            }
        }
    }

    /// 0x190aa8: the effect object's task update. A message (a1): 1 ends it (+4 = 0xf0, its end at the next frame);
    /// 0x800 a signal (when the object waits for one, +0xb0 >= 0, and the signal word 0x1f4220 is 1000 or more):
    /// 0x1000 runs the commands at +0xb8 (when any) and ends it, the object's own signal (+0xb0, and the sender
    /// 0x1f421c 0 or the object's +0xa0) runs the commands at +0xb4 (the wait cleared, the counter 0x20df28
    /// counted); 1 when taken. The frame: state 0 becomes 1; state 1 steps the animators (0x190eec, list +0xe8),
    /// and when not paused runs the commands when the wait (+0xcc) is 0 or counts down to 0, then the commands at
    /// +0xd4 each frame (when any, +0xd0 kept); when the state is no longer 1 (and at 0xf0) it becomes 0xf1, the
    /// end: the object's kind (+0 byte) frees its buffers (kinds 0, 1, 3, 5: the models' nodes at +0xe0 (+0xdc of
    /// them, 0x18 bytes each) unlinked (0x16e54c) and their flag 0x100 cleared; 2 the buffer +0xe4; 5 also clears
    /// the word +0x90 points at; 6 clears its slot in 0x1f7550; 7 the buffer +0xe0) and the task is removed.
    pub(crate) fn f_190aa8(&mut self, a0: u32, a1: u32) -> u32 {
        let s1 = a0;
        if a1 != 0 {
            if a1 & 1 == 0 {
                if a1 & 0x800 == 0 {
                    return 0;
                }
                if self.ram.ri32(s1 + 0xb0) < 0 {
                    return 0;
                }
                let sig = self.ram.ri32(0x001f_4220);
                if sig < 1000 {
                    return 0;
                }
                if sig != 0x1000 {
                    if sig != self.ram.ri32(s1 + 0xb0) {
                        return 0;
                    }
                    let from = self.ram.r32(0x001f_421c);
                    if from != 0 && from != self.ram.r32(s1 + 0xa0) {
                        return 0;
                    }
                    let p = self.ram.r32(s1 + 0xb4);
                    self.ram.w32(s1 + 0xd0, p);
                    self.ram.w32(s1 + 0xb0, 0);
                    self.ram.w32(s1 + 0xcc, 0);
                    self.f_124d1c();
                    self.w3a_run(s1);
                    return 1;
                }
                let p = self.ram.r32(s1 + 0xb8);
                if p != 0 {
                    self.ram.w32(s1 + 0xd0, p);
                    self.w3a_run(s1);
                }
            }
            self.ram.w32(s1 + 4, 0xf0);
            return 1;
        }
        let state = self.ram.ri32(s1 + 4);
        let mut step = false;
        if state == 1 {
            step = true;
        } else if state < 2 {
            if state != 0 {
                return 0;
            }
            self.ram.w32(s1 + 4, 1);
            step = true;
        } else if state != 0xf0 && state != 0xf1 {
            return 0;
        }
        if step {
            self.f_190eec(s1 + 0xe8);
            if self.ram.ri16(PAUSE) == 0 {
                let cc = self.ram.ri32(s1 + 0xcc);
                let mut run = cc == 0;
                if cc > 0 {
                    let n = cc - 1;
                    self.ram.wi32(s1 + 0xcc, n);
                    run = n == 0;
                }
                if run {
                    self.w3a_run(s1);
                }
            }
            let each = self.ram.r32(s1 + 0xd4);
            if each != 0 {
                let saved = self.ram.r32(s1 + 0xd0);
                self.ram.w32(s1 + 0xd0, each);
                self.w3a_run(s1);
                self.ram.w32(s1 + 0xd0, saved);
            }
            if self.ram.ri32(s1 + 4) == 1 {
                return 0;
            }
        }
        if state != 0xf1 || step {
            self.ram.w32(s1 + 4, 0xf1);
        }
        let kind = self.ram.r8(s1);
        match kind {
            0 | 1 | 3 | 5 => {
                let mut i: i32 = 0;
                while i < self.ram.ri32(s1 + 0xdc) {
                    let off = (i as u32).wrapping_mul(0x18);
                    let node = self.ram.r32(self.ram.r32(s1 + 0xe0).wrapping_add(off) + 8);
                    self.f_16e54c(node);
                    let p = self.ram.r32(self.ram.r32(s1 + 0xe0).wrapping_add(off) + 4);
                    let v = self.ram.r32(p) & 0xffff_feff;
                    self.ram.w32(p, v);
                    i += 1;
                }
                let b = self.ram.r32(s1 + 0xe0);
                if b != 0 {
                    self.f_123424(POOL, b);
                }
                self.ram.w32(s1 + 0xe0, 0);
                if kind == 5 {
                    let p = self.ram.r32(s1 + 0x90);
                    self.ram.w32(p, 0);
                }
            }
            2 => {
                let b = self.ram.r32(s1 + 0xe4);
                if b != 0 {
                    self.f_123424(POOL, b);
                }
                self.ram.w32(s1 + 0xe4, 0);
            }
            6 => {
                let a = (self.ram.r32(s1 + 0x5c) << 2).wrapping_add(self.ram.r32(s1 + 0x58) << 5).wrapping_add(0x001f_7550);
                self.ram.w32(a, 0);
            }
            7 => {
                let b = self.ram.r32(s1 + 0xe0);
                if b != 0 {
                    self.f_123424(POOL, b);
                }
                self.ram.w32(s1 + 0xe0, 0);
            }
            _ => {}
        }
        self.f_1254ac(s1);
        0
    }

    /// 0x124d1c: the counter at gp - 0x5fc8 (0x20df28) counted up.
    pub(crate) fn f_124d1c(&mut self) {
        let v = self.ram.r32(0x0020_df28).wrapping_add(1);
        self.ram.w32(0x0020_df28, v);
    }

    /// 0x16e54c: a model's draw node (a0 + 4: +4 previous, +8 next) unlinked from its list, the list's count (the
    /// half word 0x1f6ce0) counted down.
    pub(crate) fn f_16e54c(&mut self, a0: u32) {
        let n = self.ram.r16(0x001f_6ce0).wrapping_sub(1);
        self.ram.w16(0x001f_6ce0, n);
        self.w3a_unlink(a0.wrapping_add(4));
    }

    /// 0x10743c: the three floats at a1 copied to the model object a0's texture scroll (its +0xc record's +0x10).
    pub(crate) fn f_10743c(&mut self, a0: u32, a1: u32) {
        let v = self.ram.r32(a0 + 0xc);
        for k in 0..3 {
            let f = self.ram.rf32(a1 + 4 * k);
            self.ram.wf32(v + 0x10 + 4 * k, f);
        }
    }

    /// 0x107510: the model object a0's texture scroll (its +0xc record's +0x10) moved by the vector a1 (0x17b0fc),
    /// its u and v each wrapped into 0..1 once (below 0 plus 1, above 1 minus 1).
    pub(crate) fn f_107510(&mut self, a0: u32, a1: u32) {
        let s0 = self.ram.r32(a0 + 0xc);
        self.f_17b0fc(s0 + 0x10, s0 + 0x10, a1);
        for off in [0x10, 0x14] {
            let x = self.ram.rf32(s0 + off);
            if x < 0.0 {
                self.ram.wf32(s0 + off, x + 1.0);
            } else if 1.0 < x {
                self.ram.wf32(s0 + off, x - 1.0);
            }
        }
    }

    /// 0x19068c: the matrix (0x40 bytes in the model object a1's +0x1c) of the effect bone a2 of the fighter a0 (its
    /// beast form's bone map +0x2c when flag 4, else +0x28: a2 mapped when below its count) by the model's slot
    /// (0x16e40c); 0 when the model has none.
    pub(crate) fn f_19068c(&mut self, a0: u32, a1: u32, a2: u32) -> u32 {
        let map = if self.ram.r32(a0) & 4 != 0 { self.ram.r32(a0 + 0x2c) } else { self.ram.r32(a0 + 0x28) };
        let slot = if (a2 as i32) < self.ram.ri16(map) as i32 { self.ram.ri16((a2 << 1).wrapping_add(map) + 2) as i32 as u32 } else { a2 };
        let k = self.f_16e40c(a1, slot) as i32;
        if k >= 0 {
            ((k as u32) << 6).wrapping_add(self.ram.r32(a1 + 0x1c))
        } else {
            0
        }
    }

    /// 0x190eec: the effect object's animators (the list whose head node is a0: each node +0 its animator, +4
    /// previous, +8 next; the head's word 1 ends it) stepped by their kind (the animator's +0), most only when not
    /// paused, each unlinked (its node at +4) when its count runs out: 0 a vector moved by a step, 1 a float, 2 a
    /// vector with an accelerating step, 3 two floats, 4 a vector then a word set at the end, 5 a particle (a model
    /// part's position, size and spread re-aimed by its record's kinds when its count runs out, +0x54 times), 6 a
    /// vector pulled towards a point (a centripetal step), 7 two integer blinks (on / off counts, repeats), 8 a
    /// texture scroll by two stepped floats (0x10743c), 9 a direction turned towards a fighter's bone, 10 a vector
    /// moved along a direction with a growing step, 11 / 12 the trail ribbons (0x1a7dfc / 0x1a891c, unlinked when
    /// they give non-zero).
    pub(crate) fn f_190eec(&mut self, a0: u32) {
        let sp = frame_enter(&mut self.ram, 0x10);
        let mut s2 = self.ram.r32(a0 + 8);
        loop {
            if self.ram.r32(s2) == 1 {
                break;
            }
            let o = self.ram.r32(s2);
            let kind = self.ram.r32(o);
            if kind < 0xd {
                if kind <= 10 && self.ram.ri16(PAUSE) != 0 {
                    s2 = self.ram.r32(s2 + 8);
                    continue;
                }
                self.w3a_animator(kind, o, sp);
            }
            s2 = self.ram.r32(s2 + 8);
        }
        frame_leave(&mut self.ram, sp, 0x10);
    }

    /// One animator of 0x190eec (kind `kind`, at `o`, not paused), `sp` the 16-byte stack buffer.
    fn w3a_animator(&mut self, kind: u32, o: u32, sp: u32) {
        match kind {
            0 => {
                if self.ram.r32(o + 0x24) == 0 {
                    self.w3a_unlink(o + 4);
                    return;
                }
                let p = self.ram.r32(o + 0x20);
                let v = vadd(self.w3a_lq(p), self.w3a_lq(o + 0x10));
                self.w3a_sq(p, v);
                let n = self.ram.r32(o + 0x24).wrapping_sub(1);
                self.ram.w32(o + 0x24, n);
            }
            1 => {
                if self.ram.r32(o + 0x18) == 0 {
                    self.w3a_unlink(o + 4);
                    return;
                }
                let p = self.ram.r32(o + 0x14);
                let f = self.ram.rf32(p) + self.ram.rf32(o + 0x10);
                self.ram.wf32(p, f);
                let n = self.ram.r32(o + 0x18).wrapping_sub(1);
                self.ram.w32(o + 0x18, n);
            }
            2 => {
                if self.ram.r32(o + 0x34) == 0 {
                    self.w3a_unlink(o + 4);
                    return;
                }
                let p = self.ram.r32(o + 0x30);
                let v = vadd(self.w3a_lq(p), self.w3a_lq(o + 0x10));
                self.w3a_sq(p, v);
                let v = vadd(self.w3a_lq(o + 0x10), self.w3a_lq(o + 0x20));
                self.w3a_sq(o + 0x10, v);
                let n = self.ram.r32(o + 0x34).wrapping_sub(1);
                self.ram.w32(o + 0x34, n);
            }
            3 => {
                if self.ram.r32(o + 0x20) == 0 {
                    self.w3a_unlink(o + 4);
                    return;
                }
                let p = self.ram.r32(o + 0x18);
                let f = self.ram.rf32(p) + self.ram.rf32(o + 0x10);
                self.ram.wf32(p, f);
                let p = self.ram.r32(o + 0x1c);
                let f = self.ram.rf32(p) + self.ram.rf32(o + 0x14);
                self.ram.wf32(p, f);
                let n = self.ram.r32(o + 0x20).wrapping_sub(1);
                self.ram.w32(o + 0x20, n);
            }
            4 => {
                if self.ram.r32(o + 0x2c) == 0 {
                    self.w3a_unlink(o + 4);
                    let p = self.ram.r32(o + 0x24);
                    let w = self.ram.r32(o + 0x28);
                    self.ram.w32(p, w);
                    return;
                }
                let p = self.ram.r32(o + 0x20);
                let v = vadd(self.w3a_lq(p), self.w3a_lq(o + 0x10));
                self.w3a_sq(p, v);
                let n = self.ram.r32(o + 0x2c).wrapping_sub(1);
                self.ram.w32(o + 0x2c, n);
            }
            5 => self.w3a_particle(o, sp),
            6 => {
                if self.ram.r32(o + 0x44) == 0 {
                    self.w3a_unlink(o + 4);
                    return;
                }
                let p = self.ram.r32(o + 0x10);
                let v = vadd(self.w3a_lq(p), self.w3a_lq(o + 0x20));
                self.w3a_sq(p, v);
                self.w3a_copy(sp, self.ram.r32(o + 0x10));
                self.ram.wf32(sp + 0xc, 0.0);
                self.ram.wf32(sp + 4, 0.0);
                let d = vsub(self.w3a_lq(o + 0x30), self.w3a_lq(sp));
                self.w3a_sq(sp, d);
                let d = vnorm(self.w3a_lq(sp));
                self.w3a_sq(sp, d);
                let l = vlen(self.w3a_lq(o + 0x20));
                let f = ps2_div(l * l, self.ram.rf32(o + 0x40));
                let d = vscale(self.w3a_lq(sp), f);
                self.w3a_sq(sp, d);
                let v = vadd(self.w3a_lq(o + 0x20), self.w3a_lq(sp));
                self.w3a_sq(o + 0x20, v);
                let n = self.ram.r32(o + 0x44).wrapping_sub(1);
                self.ram.w32(o + 0x44, n);
            }
            7 => self.w3a_blink(o),
            8 => self.w3a_scroll(o),
            9 => {
                if self.ram.r32(o + 0x24) == 0 {
                    self.w3a_unlink(o + 4);
                    return;
                }
                let f = self.ram.r32(o + 0x18);
                let m = self.f_19068c(self.ram.r32(f + 0x114), self.ram.r32(f + 0x110), self.ram.r32(o + 0x1c));
                let d = vsub(self.w3a_lq(self.ram.r32(o + 0x14)), self.w3a_lq(m + 0x30));
                self.w3a_sq(sp, d);
                let d = vnorm(self.w3a_lq(sp));
                self.w3a_sq(sp, d);
                let p = self.ram.r32(o + 0x10);
                let t = self.ram.rf32(o + 0x20);
                let a = self.w3a_lq(sp);
                let b = self.w3a_lq(p);
                // VMOVE.w, VADDw.x (1), VSUB.x (1 - t), VMULAx.xyz (a t), VMADDx.xyz (+ b (1 - t))
                let u = 1.0 - t;
                let r = [a[0] * t + b[0] * u, a[1] * t + b[1] * u, a[2] * t + b[2] * u, a[3]];
                self.w3a_sq(sp, r);
                let r = vnorm(self.w3a_lq(sp));
                self.w3a_sq(p, r);
                let n = self.ram.r32(o + 0x24).wrapping_sub(1);
                self.ram.w32(o + 0x24, n);
            }
            10 => {
                if self.ram.r32(o + 0x20) == 0 {
                    self.w3a_unlink(o + 4);
                    return;
                }
                let d = vnorm(self.w3a_lq(self.ram.r32(o + 0x1c)));
                self.w3a_sq(sp, d);
                let d = vscale3(self.w3a_lq(sp), self.ram.rf32(o + 0x10));
                self.w3a_sq(sp, d);
                let p = self.ram.r32(o + 0x18);
                let v = vadd(self.w3a_lq(p), self.w3a_lq(sp));
                self.w3a_sq(p, v);
                let f = self.ram.rf32(o + 0x10) + self.ram.rf32(o + 0x14);
                self.ram.wf32(o + 0x10, f);
                let n = self.ram.r32(o + 0x20).wrapping_sub(1);
                self.ram.w32(o + 0x20, n);
            }
            11 => {
                if self.f_1a7dfc(o) != 0 {
                    self.w3a_unlink(o + 4);
                }
            }
            12 => {
                if self.f_1a891c(o) != 0 {
                    self.w3a_unlink(o + 4);
                }
            }
            _ => {}
        }
    }

    /// 0x190eec's kind 5: a particle. While +0x4c counts down it waits; while +0x50 counts down its model part
    /// (+0x48) moves by +0x10 (position +0x70), grows by +0x40 (+0x20, +0x24), its spread (+0x60) moves by +0x20
    /// which accelerates by +0x30; then it restarts (+0x54 times, then unlinked) from its record (+0x44): a random
    /// duration, the step towards the record's end point, the size's step, the spread by the record's kind (+0:
    /// 0 a random direction around a point, 1 a point, 2 a fighter's bone, 3 a random direction around a bone) and
    /// its motion's kind (+2).
    fn w3a_particle(&mut self, s0: u32, sp: u32) {
        let n = self.ram.r32(s0 + 0x4c);
        if n != 0 {
            self.ram.w32(s0 + 0x4c, n.wrapping_sub(1));
            return;
        }
        let n = self.ram.r32(s0 + 0x50);
        if n != 0 {
            self.ram.w32(s0 + 0x50, n.wrapping_sub(1));
            let p = self.ram.r32(s0 + 0x48) + 0x70;
            let v = vadd(self.w3a_lq(p), self.w3a_lq(s0 + 0x10));
            self.w3a_sq(p, v);
            let m = self.ram.r32(s0 + 0x48);
            let f = self.ram.rf32(m + 0x20) + self.ram.rf32(s0 + 0x40);
            self.ram.wf32(m + 0x20, f);
            let m = self.ram.r32(s0 + 0x48);
            let f = self.ram.rf32(m + 0x24) + self.ram.rf32(s0 + 0x40);
            self.ram.wf32(m + 0x24, f);
            let p = self.ram.r32(s0 + 0x48) + 0x60;
            let v = vadd(self.w3a_lq(p), self.w3a_lq(s0 + 0x20));
            self.w3a_sq(p, v);
            let v = vadd(self.w3a_lq(s0 + 0x20), self.w3a_lq(s0 + 0x30));
            self.w3a_sq(s0 + 0x20, v);
            return;
        }
        let s1 = self.ram.r32(s0 + 0x44);
        let left = self.ram.ri32(s0 + 0x54).wrapping_sub(1);
        self.ram.wi32(s0 + 0x54, left);
        if left == -1 {
            self.w3a_unlink(s0 + 4);
            return;
        }
        let r = self.f_1ebc38();
        let lo = self.ram.ri32(s1 + 8);
        let mut d = self.ram.ri32(s1 + 0xc).wrapping_sub(lo).wrapping_mul((r & 0x7fff) as i32);
        if d < 0 {
            d = d.wrapping_add(0x7fff);
        }
        let dur = (d >> 15).wrapping_add(lo);
        self.ram.wi32(s0 + 0x50, dur);
        let m = self.ram.r32(s0 + 0x48);
        self.ram.wi32(m + 0x1c, dur);
        let v = vsub(self.w3a_lq(s1 + 0x30), self.w3a_lq(s1 + 0x20));
        self.w3a_sq(s0 + 0x10, v);
        let f2 = self.ram.ri32(s0 + 0x50) as f32;
        let v = vscale(self.w3a_lq(s0 + 0x10), ps2_div(1.0, f2));
        self.w3a_sq(s0 + 0x10, v);
        let g = ps2_div(self.ram.rf32(s1 + 0x1c) - self.ram.rf32(s1 + 0x18), f2);
        self.ram.wf32(s0 + 0x40, g);
        let a0 = self.ram.r32(s0 + 0x48);
        self.w3a_copy(a0 + 0x70, s1 + 0x20);
        self.ram.wf32(a0 + 0x20, self.ram.rf32(s1 + 0x18));
        let m = self.ram.r32(s0 + 0x48);
        self.ram.wf32(m + 0x24, self.ram.rf32(s1 + 0x18));
        match self.ram.ri16(s1) {
            0 => {
                let dir = self.w3a_rand_dir(sp);
                let k = self.ram.rf32(s1 + 0x44);
                let r = self.f_1ebc38() as i32 as f32;
                let f = -k + (k + k) * r * RAND_SCALE;
                let v = vscale3(dir, f);
                self.w3a_sq(sp, v);
                let c = self.w3a_lq(self.ram.r32(s1 + 0x40) + 0x30);
                let v = vadd(c, self.w3a_lq(sp));
                self.w3a_sq(self.ram.r32(s0 + 0x48) + 0x60, v);
            }
            1 => {
                let dst = self.ram.r32(s0 + 0x48) + 0x60;
                self.w3a_copy(dst, self.ram.r32(s1 + 0x40) + 0x30);
            }
            2 => {
                let f = self.ram.r32(s1 + 0x50);
                let m = self.f_19068c(self.ram.r32(f + 0x114), self.ram.r32(f + 0x110), self.ram.r32(s1 + 0x58));
                let dst = self.ram.r32(s0 + 0x48) + 0x60;
                self.w3a_copy(dst, m + 0x30);
            }
            3 => {
                let f = self.ram.r32(s1 + 0x50);
                let s3 = self.f_19068c(self.ram.r32(f + 0x114), self.ram.r32(f + 0x110), self.ram.r32(s1 + 0x58));
                let dir = self.w3a_rand_dir(sp);
                let hi = self.ram.rf32(s1 + 0x64);
                let lo = self.ram.rf32(s1 + 0x60);
                let r = self.f_1ebc38() as i32 as f32;
                let f = (hi - lo) * r * RAND_SCALE + lo;
                let v = vscale3(dir, f);
                self.w3a_sq(sp, v);
                let v = vadd(self.w3a_lq(s3 + 0x30), self.w3a_lq(sp));
                self.w3a_sq(self.ram.r32(s0 + 0x48) + 0x60, v);
            }
            _ => {}
        }
        let motion = self.ram.ri16(s1 + 2) as i32 as u32;
        let tail = |m: &mut Machine, f0: f32| {
            // the spread's speed against the step's: the duration at most their ratio
            let v = vscale(m.w3a_lq(s0 + 0x20), -f0);
            m.w3a_sq(s0 + 0x20, v);
            let v = vscale(m.w3a_lq(s0 + 0x30), 0.0);
            m.w3a_sq(s0 + 0x30, v);
            let l1 = vlen(m.w3a_lq(sp));
            let l2 = vlen(m.w3a_lq(s0 + 0x20));
            let mut a = ps2_div(l1, l2) as i32;
            if a < 0 {
                a = a.wrapping_neg();
            }
            let v0 = m.ram.ri32(s0 + 0x50);
            m.ram.wi32(s0 + 0x50, if a < v0 { a } else { v0 });
        };
        match motion {
            0 | 1 => {
                let v = vscale(self.w3a_lq(s0 + 0x20), 0.0);
                self.w3a_sq(s0 + 0x20, v);
                let v = vscale(self.w3a_lq(s0 + 0x30), 0.0);
                self.w3a_sq(s0 + 0x30, v);
                if motion == 0 {
                    self.ram.wf32(s0 + 0x34, self.ram.rf32(0x0020_c264));
                } else {
                    self.ram.wf32(s0 + 0x24, self.ram.rf32(s1 + 0x14));
                }
            }
            2 | 4 => {
                let src = if motion == 2 { self.ram.r32(s1 + 0x40) } else { self.ram.r32(s1 + 0x50) };
                let d = vsub(self.w3a_lq(self.ram.r32(s0 + 0x48) + 0x60), self.w3a_lq(src + 0x30));
                self.w3a_sq(sp, d);
                let n = vnorm(self.w3a_lq(sp));
                self.w3a_sq(s0 + 0x20, n);
                let f0 = self.ram.rf32(s1 + 0x10);
                tail(self, f0);
            }
            3 => {
                let x = self.w3a_rand_f(512.0, -256.0);
                self.ram.wf32(sp, x);
                let y = self.w3a_rand_f(512.0, -256.0);
                self.ram.wf32(sp + 4, y);
                let z = self.w3a_rand_f(512.0, -256.0);
                self.ram.wf32(sp + 8, z);
                let v = vnorm(self.w3a_lq(sp));
                self.w3a_sq(sp, v);
                self.ram.w32(sp + 0xc, 0);
                let v = vscale3(self.w3a_lq(sp), self.ram.rf32(s1 + 0x10));
                self.w3a_sq(s0 + 0x20, v);
                let v = vscale3(self.w3a_lq(sp), self.ram.rf32(s1 + 0x14));
                self.w3a_sq(sp, v);
                let f = self.ram.ri32(s0 + 0x50) as f32;
                let v = vscale(self.w3a_lq(sp), ps2_div(1.0, f));
                self.w3a_sq(s0 + 0x30, v);
            }
            _ => {}
        }
    }

    /// 0x190eec's kind 7: two integer values (+0x1c, +0x20) each stepped (+0x2c / +0x2e) every few frames (+0x30 /
    /// +0x32 reloads, counters +0x34 / +0x36) a number of times (+0x38 / +0x3a reloads, +0x3c / +0x3e) before they
    /// restart (+0x24 / +0x28); written to +0x10 / +0x14's words while the total (+0x42, reloaded from +0x40 for
    /// +0x44 repeats) lasts, then +0x18's word cleared (no repeats left) and unlinked; +0x48 frames at most.
    fn w3a_blink(&mut self, a0: u32) {
        if self.ram.r32(a0 + 0x48) == 0 {
            self.w3a_unlink(a0 + 4);
            return;
        }
        let dec = |m: &mut Machine, off: u32| -> u16 {
            let v = m.ram.r16(a0 + off).wrapping_sub(1);
            m.ram.w16(a0 + off, v);
            v
        };
        if dec(self, 0x34) == 0 {
            self.ram.w16(a0 + 0x34, self.ram.r16(a0 + 0x30));
            if dec(self, 0x3c) != 0 {
                let v = (self.ram.ri16(a0 + 0x2c) as i32).wrapping_add(self.ram.ri32(a0 + 0x1c));
                self.ram.wi32(a0 + 0x1c, v);
                dec(self, 0x42);
            } else {
                self.ram.w16(a0 + 0x3c, self.ram.r16(a0 + 0x38));
                self.ram.w32(a0 + 0x1c, self.ram.r32(a0 + 0x24));
            }
        }
        if dec(self, 0x36) == 0 {
            self.ram.w16(a0 + 0x36, self.ram.r16(a0 + 0x32));
            let v = if dec(self, 0x3e) != 0 {
                (self.ram.ri16(a0 + 0x2e) as i32).wrapping_add(self.ram.ri32(a0 + 0x20)) as u32
            } else {
                self.ram.w16(a0 + 0x3e, self.ram.r16(a0 + 0x3a));
                self.ram.r32(a0 + 0x28)
            };
            self.ram.w32(a0 + 0x20, v);
            dec(self, 0x42);
        }
        if self.ram.ri16(a0 + 0x42) > 0 {
            let p = self.ram.r32(a0 + 0x10);
            self.ram.w32(p, self.ram.r32(a0 + 0x1c));
            let p = self.ram.r32(a0 + 0x14);
            self.ram.w32(p, self.ram.r32(a0 + 0x20));
        } else if self.ram.ri16(a0 + 0x44) == 0 {
            let p = self.ram.r32(a0 + 0x18);
            self.ram.w32(p, 0);
            self.w3a_unlink(a0 + 4);
        } else if dec(self, 0x44) == 0 {
            self.w3a_unlink(a0 + 4);
        } else {
            self.ram.w16(a0 + 0x42, self.ram.r16(a0 + 0x40));
            self.ram.w16(a0 + 0x34, self.ram.r16(a0 + 0x30));
            self.ram.w16(a0 + 0x36, self.ram.r16(a0 + 0x32));
            self.ram.w16(a0 + 0x3c, self.ram.r16(a0 + 0x38));
            self.ram.w16(a0 + 0x3e, self.ram.r16(a0 + 0x3a));
            let v1 = self.ram.r32(a0 + 0x24);
            self.ram.w32(a0 + 0x1c, v1);
            self.ram.w32(a0 + 0x20, self.ram.r32(a0 + 0x28));
            let p = self.ram.r32(a0 + 0x10);
            self.ram.w32(p, v1);
            let p = self.ram.r32(a0 + 0x14);
            self.ram.w32(p, self.ram.r32(a0 + 0x20));
        }
        let n = self.ram.r32(a0 + 0x48).wrapping_sub(1);
        self.ram.w32(a0 + 0x48, n);
    }

    /// 0x190eec's kind 8: a texture scroll: u (+0x20) and v (+0x24) stepped (+0x30 / +0x34) every few frames
    /// (+0x38 / +0x3a reloads, counters +0x3c / +0x3e) a number of times (+0x40 / +0x42, counters +0x44 / +0x46)
    /// before they restart at 0, all restarting when the total (+0x4a, reloaded from +0x48) runs out; each kept in
    /// -1..1 and given to the model object +0x10 (0x10743c); +0x4c frames.
    fn w3a_scroll(&mut self, s0: u32) {
        if self.ram.r32(s0 + 0x4c) == 0 {
            self.w3a_unlink(s0 + 4);
            return;
        }
        let dec = |m: &mut Machine, off: u32| -> u16 {
            let v = m.ram.r16(s0 + off).wrapping_sub(1);
            m.ram.w16(s0 + off, v);
            v
        };
        if dec(self, 0x3c) == 0 {
            self.ram.w16(s0 + 0x3c, self.ram.r16(s0 + 0x38));
            if dec(self, 0x44) != 0 {
                let f = self.ram.rf32(s0 + 0x20) + self.ram.rf32(s0 + 0x30);
                self.ram.wf32(s0 + 0x20, f);
                dec(self, 0x4a);
            } else {
                self.ram.w16(s0 + 0x44, self.ram.r16(s0 + 0x40));
                self.ram.w32(s0 + 0x20, 0);
            }
        }
        if dec(self, 0x3e) == 0 {
            self.ram.w16(s0 + 0x3e, self.ram.r16(s0 + 0x3a));
            if dec(self, 0x46) != 0 {
                let f = self.ram.rf32(s0 + 0x24) + self.ram.rf32(s0 + 0x34);
                self.ram.wf32(s0 + 0x24, f);
            } else {
                self.ram.w16(s0 + 0x46, self.ram.r16(s0 + 0x42));
                self.ram.w32(s0 + 0x24, 0);
            }
            dec(self, 0x4a);
        }
        if self.ram.r16(s0 + 0x4a).wrapping_add(1) < 2 {
            self.ram.w16(s0 + 0x4a, self.ram.r16(s0 + 0x48));
            self.ram.w16(s0 + 0x3c, self.ram.r16(s0 + 0x38));
            self.ram.w16(s0 + 0x3e, self.ram.r16(s0 + 0x3a));
            self.ram.w16(s0 + 0x44, self.ram.r16(s0 + 0x40));
            self.ram.w16(s0 + 0x46, self.ram.r16(s0 + 0x42));
            self.w3a_sq(s0 + 0x20, [0.0; 4]);
        }
        for off in [0x20, 0x24] {
            let f = self.ram.rf32(s0 + off);
            if 1.0 <= f {
                self.ram.wf32(s0 + off, f - 1.0);
            } else if f <= -1.0 {
                self.ram.wf32(s0 + off, f + 1.0);
            }
        }
        self.f_10743c(self.ram.r32(s0 + 0x10), s0 + 0x20);
        let n = self.ram.r32(s0 + 0x4c).wrapping_sub(1);
        self.ram.w32(s0 + 0x4c, n);
    }

    /// 0x1a7dfc: the sword trail's step (kind 11): state 0 records the followed point (+0x18's +0x60) into the
    /// ring +0x1c (+0x28 entries, +0x2c the next, +0x2a the count) until +0x32 runs out (then state 1), state 1
    /// records likewise until +0x34 runs out (1: the trail is done); not paused, then drawn (0x1a7f74) when its
    /// segments (+0x2e) are more than 0, else "program not create as yat" printed. 0 while it lasts.
    pub(crate) fn f_1a7dfc(&mut self, a0: u32) -> u32 {
        let a1 = a0;
        let mut state = self.ram.ri32(a1 + 0x10);
        if state != 1 {
            if state > 1 || state != 0 {
                return 0;
            }
            if self.ram.ri16(PAUSE) == 0 {
                self.w3a_trail_record(a1);
                let v = self.ram.r16(a1 + 0x32).wrapping_sub(1);
                self.ram.w16(a1 + 0x32, v);
                if (v as i16) < 0 {
                    self.ram.w32(a1 + 0x10, 1);
                }
            }
            state = self.ram.ri32(a1 + 0x10);
            if state == 0 {
                return 0;
            }
        }
        if self.ram.ri16(PAUSE) == 0 {
            self.w3a_trail_record(a1);
            let v = self.ram.r16(a1 + 0x34).wrapping_sub(1);
            self.ram.w16(a1 + 0x34, v);
            if (v as i16) < 0 {
                return 1;
            }
        }
        if self.ram.ri16(a1 + 0x2e) <= 0 {
            self.f_1ebbd8(0x0020_6330);
        } else {
            self.f_1a7f74(a1);
            self.f_11c2d8();
        }
        0
    }

    /// The trail's point recorded (0x1a7dfc): +0x18's +0x60 into the ring entry +0x2c, +0x2c advanced modulo
    /// +0x28, the count +0x2a grown up to +0x28.
    fn w3a_trail_record(&mut self, a1: u32) {
        let a0 = self.ram.ri16(a1 + 0x2c) as i32;
        let dst = ((a0 as u32) << 4).wrapping_add(self.ram.r32(a1 + 0x1c));
        self.w3a_copy(dst, self.ram.r32(a1 + 0x18) + 0x60);
        let n = self.ram.ri16(a1 + 0x28) as i32;
        let next = if n == 0 { 0 } else { (a0 + 1).wrapping_rem(n) };
        self.ram.w16(a1 + 0x2c, next as u16);
        if (self.ram.ri16(a1 + 0x2a) as i32) < n {
            let c = self.ram.r16(a1 + 0x2a).wrapping_add(1);
            self.ram.w16(a1 + 0x2a, c);
        }
    }

    /// A strip of vertex pairs drawn (the ribbons' packets: PRIM `prim`, TEX0 `tex0` (context 1), RGBAQ `rgbaq`,
    /// then UV and XYZF2 per vertex, PACKED): the registers set as the packet leaves them and each pair with the
    /// one before as a quad (a triangle, the 4th corner repeating the 3rd, where only one of its two triangles is
    /// drawn: a vertex with ADC set draws none).
    fn w3a_strip(&mut self, prim: u64, tex0: u64, rgbaq: u64, entry: u32, verts: &[(u64, [u32; 4])]) {
        self.gs_regs[0x00] = prim;
        self.gs_regs[0x06] = tex0;
        self.gs_regs[0x01] = rgbaq;
        let tex: Option<TexRef> = if entry != 0 { self.tex_ref(entry) } else { None };
        let halved = self.ram.r8(0x001f_420f) == 0;
        let rgba = (rgbaq as u32).to_le_bytes();
        let xy = |w: &[u32; 4]| [(w[0] & 0xffff) as f32 / 16.0, (w[1] & 0xffff) as f32 / 16.0];
        let uv = |v: u64| [(v & 0x3fff) as f32 / 16.0, ((v >> 32) & 0x3fff) as f32 / 16.0];
        let z = |w: &[u32; 4]| (w[2] >> 4) & 0xff_ffff;
        let adc = |w: &[u32; 4]| w[3] & 0x8000 != 0;
        for (u, w) in verts {
            self.gs_regs[0x03] = (u & 0x3fff) | (((u >> 32) & 0x3fff) << 16);
            self.gs_regs[0x04] = (w[0] & 0xffff) as u64 | ((w[1] & 0xffff) as u64) << 16 | (z(w) as u64) << 32 | (((w[3] >> 4) & 0xff) as u64) << 56;
        }
        let mut j = 2;
        while j + 1 < verts.len() {
            let v = [verts[j - 2], verts[j - 1], verts[j], verts[j + 1]];
            let (a, b) = (!adc(&v[2].1), !adc(&v[3].1));
            let pick: Option<[usize; 4]> = match (a, b) {
                (true, true) => Some([0, 1, 2, 3]),
                (true, false) => Some([0, 1, 2, 2]),
                (false, true) => Some([1, 2, 3, 3]),
                (false, false) => None,
            };
            if let Some(k) = pick {
                self.draws.push(Draw2d {
                    shade: None,
                    xy: k.map(|i| xy(&v[i].1)),
                    uv: k.map(|i| uv(v[i].0)),
                    tex,
                    rgba,
                    tex_alpha: tex0 & (1 << 34) != 0,
                    z: k.iter().map(|&i| z(&v[i].1)).max().unwrap_or(0),
                    prim: prim as u32,
                    alpha: self.gs_alpha,
                    halved,
                });
            }
            j += 2;
        }
    }

    /// One vertex pair of a ribbon: the points at sp + 0x40 / sp + 0x50 projected (0x17ac78) into sp + 0x10 /
    /// sp + 0x20 (the second only when the first is not clipped), the history `hist` shifted with bit 0 the pair
    /// clipped, both vertices' ADC set when this pair or the one before was; UV (u, v) and (u, v + dv).
    fn w3a_ribbon_pair(&mut self, sp: u32, hist: &mut u32, u: u32, v: u32, dv: u32, out: &mut Vec<(u64, [u32; 4])>) {
        *hist <<= 1;
        let mut clip = self.f_17ac78(sp + 0x10, VIEW_PROJECTION, sp + 0x40, 0, 0, 0, 0, 0.0, 0.0) != 0;
        if !clip {
            clip = self.f_17ac78(sp + 0x20, VIEW_PROJECTION, sp + 0x50, 0, 0, 0, 0, 0.0, 0.0) != 0;
        }
        if clip {
            *hist |= 1;
        }
        if *hist & 3 != 0 {
            let w = self.ram.r32(sp + 0x1c) | 0x8000;
            self.ram.w32(sp + 0x1c, w);
            let w = self.ram.r32(sp + 0x2c) | 0x8000;
            self.ram.w32(sp + 0x2c, w);
        }
        let quad = |m: &Machine, a: u32| [m.ram.r32(a), m.ram.r32(a + 4), m.ram.r32(a + 8), m.ram.r32(a + 12)];
        self.ram.w32(sp, u);
        self.ram.w32(sp + 4, v);
        let uv0 = self.ram.r64(sp);
        out.push((uv0, quad(self, sp + 0x10)));
        self.ram.w32(sp + 4, dv.wrapping_add(v));
        let uv1 = self.ram.r64(sp);
        out.push((uv1, quad(self, sp + 0x20)));
    }

    /// The ribbons' TEX0 from the texture entry `e` (TBP, TBW, PSM, TW, TH, TCC 1), with its CLUT (CBP, CPSM, CLD 1)
    /// when `clut`.
    fn w3a_tex0(&self, e: u32, clut: bool) -> u64 {
        let mut t =
            self.ram.r16(e + 0x1c) as u64 | (self.ram.r16(e + 0x20) as u64) << 14 | (self.ram.r16(e + 0x1e) as u64) << 20 | (self.ram.r8(e + 0x22) as u64) << 26 | (self.ram.r8(e + 0x23) as u64) << 30;
        if clut {
            let c = self.ram.r32(e);
            t |= (self.ram.r16(c + 6) as u64) << 37 | (self.ram.r16(c + 8) as u64) << 51 | 0x2000_0000_0000_0000;
        }
        t | 1 << 34
    }

    /// 0x1a7f74: the sword trail drawn: a textured, blended triangle strip (PRIM 0x154, the texture +0x14's +0x2c
    /// with its CLUT, the colour the integers of +0x18's +0x70) along a quadratic B-spline through the ring of
    /// recorded points (+0x1c, +0x28 entries, +0x2a recorded, from +0x2c when full), +0x2e segments per span, each
    /// point widened across (the curve's direction x the camera's direction 0x1f4510) by the width +0x20 tapering
    /// by +0x24, the texture's u stepped along and v across (+0x18's rectangle +8..+0x14), ending at the followed
    /// point (+0x18's +0x60). Ported as its effect on the GS (GFX.md): the packet bookkeeping is left out.
    pub(crate) fn f_1a7f74(&mut self, a0: u32) {
        let s5 = a0;
        let sp = frame_enter(&mut self.ram, 0xc0);
        let tex_entry = self.ram.r32(self.ram.r32(s5 + 0x14) + 0x2c);
        let col = vftoi0(self.w3a_lq(self.ram.r32(s5 + 0x18) + 0x70));
        for (k, c) in col.iter().enumerate() {
            self.ram.wi32(sp + 4 * k as u32, *c);
        }
        let tex0 = self.w3a_tex0(tex_entry, true);
        let c = (self.ram.r32(sp + 4) << 8) | self.ram.r32(sp) | (self.ram.r32(sp + 8) << 16) | (self.ram.r32(sp + 0xc) << 24);
        let rgbaq = c as i32 as i64 as u64;
        let a2 = (self.ram.ri16(s5 + 0x2a) as i32 - 2).wrapping_mul(self.ram.ri16(s5 + 0x2e) as i32);
        let rec = self.ram.r32(s5 + 0x18);
        let mut u = self.ram.r32(rec + 8) << 4;
        let du = if a2 == 0 { 0 } else { ((self.ram.r32(rec + 0x10) << 4) as i32).wrapping_div(a2) as u32 };
        let v = self.ram.r32(rec + 0xc) << 4;
        let dv = self.ram.r32(rec + 0x14) << 4;
        let f25 = ps2_div(1.0, a2 as f32);
        let mut f21 = f25;
        let cam = vnorm(self.w3a_lq(CAMERA_DIR));
        self.w3a_sq(sp + 0x70, cam);
        let mut s3: i32 = 0;
        if self.ram.ri16(s5 + 0x28) == self.ram.ri16(s5 + 0x2a) {
            s3 = self.ram.ri16(s5 + 0x2c) as i32;
        }
        let mut hist: u32 = 0;
        let mut verts: Vec<(u64, [u32; 4])> = Vec::new();
        let at = |m: &Machine, i: i32| -> u32 {
            let n = m.ram.ri16(s5 + 0x28) as i32;
            let k = if n == 0 { 0 } else { i.wrapping_rem(n) };
            ((k as u32) << 4).wrapping_add(m.ram.r32(s5 + 0x1c))
        };
        let mut span: i32 = 0;
        while span < self.ram.ri16(s5 + 0x2a) as i32 - 2 {
            let f24 = ps2_div(1.0, self.ram.ri16(s5 + 0x2e) as f32);
            let mut f20 = f24;
            let p = vscale3(self.w3a_lq(at(self, s3)), 0.5);
            self.w3a_sq(sp + 0x30, p);
            let p = vscale3(self.w3a_lq(at(self, s3 + 1)), 0.5);
            self.w3a_sq(sp + 0x40, p);
            let p = vadd(self.w3a_lq(sp + 0x30), self.w3a_lq(sp + 0x40));
            self.w3a_sq(sp + 0x80, p);
            let mut fp: i32 = 0;
            while fp < self.ram.ri16(s5 + 0x2e) as i32 {
                let f1 = 1.0 - f20;
                let p = vscale3(self.w3a_lq(at(self, s3)), f1 * f1 * 0.5);
                self.w3a_sq(sp + 0x30, p);
                let p = vscale3(self.w3a_lq(at(self, s3 + 1)), f1 * f20 + 0.5);
                self.w3a_sq(sp + 0x40, p);
                let p = vscale3(self.w3a_lq(at(self, s3 + 2)), f20 * f20 * 0.5);
                self.w3a_sq(sp + 0x50, p);
                let p = vadd(self.w3a_lq(sp + 0x30), self.w3a_lq(sp + 0x40));
                self.w3a_sq(sp + 0x30, p);
                let p = vadd(self.w3a_lq(sp + 0x30), self.w3a_lq(sp + 0x50));
                self.w3a_sq(sp + 0x60, p);
                f20 += f24;
                let d = vsub(self.w3a_lq(sp + 0x80), self.w3a_lq(sp + 0x60));
                self.w3a_sq(sp + 0x30, d);
                let d = vnorm(self.w3a_lq(sp + 0x30));
                self.w3a_sq(sp + 0x30, d);
                let d = vcross(self.w3a_lq(sp + 0x30), self.w3a_lq(sp + 0x70));
                self.w3a_sq(sp + 0x30, d);
                let d = vnorm(self.w3a_lq(sp + 0x30));
                self.w3a_sq(sp + 0x30, d);
                let f0 = self.ram.rf32(s5 + 0x24);
                let f1 = (1.0 - f0) * f21 + f0;
                let w = self.ram.rf32(s5 + 0x20);
                let p = vscale3(self.w3a_lq(sp + 0x30), f1 * w);
                self.w3a_sq(sp + 0x40, p);
                let p = vscale3(self.w3a_lq(sp + 0x30), -w * f1);
                self.w3a_sq(sp + 0x50, p);
                let p = vadd(self.w3a_lq(sp + 0x40), self.w3a_lq(sp + 0x80));
                self.w3a_sq(sp + 0x40, p);
                let p = vadd(self.w3a_lq(sp + 0x50), self.w3a_lq(sp + 0x80));
                self.w3a_sq(sp + 0x50, p);
                self.w3a_copy(sp + 0x80, sp + 0x60);
                self.w3a_ribbon_pair(sp, &mut hist, u, v, dv, &mut verts);
                u = u.wrapping_add(du);
                fp += 1;
                f21 += f25;
            }
            span += 1;
            s3 += 1;
        }
        let w = self.ram.rf32(s5 + 0x20);
        let p = vscale3(self.w3a_lq(sp + 0x30), w);
        self.w3a_sq(sp + 0x40, p);
        let p = vscale3(self.w3a_lq(sp + 0x30), -w);
        self.w3a_sq(sp + 0x50, p);
        let end = self.ram.r32(s5 + 0x18) + 0x60;
        let p = vadd(self.w3a_lq(sp + 0x40), self.w3a_lq(end));
        self.w3a_sq(sp + 0x40, p);
        let end = self.ram.r32(s5 + 0x18) + 0x60;
        let p = vadd(self.w3a_lq(sp + 0x50), self.w3a_lq(end));
        self.w3a_sq(sp + 0x50, p);
        self.w3a_ribbon_pair(sp, &mut hist, u, v, dv, &mut verts);
        frame_leave(&mut self.ram, sp, 0xc0);
        self.w3a_strip(0x154, tex0, rgbaq, tex_entry, &verts);
    }

    /// 0x1a891c: the streamer's step (kind 12): state 0 records the followed point (+0x58's +0x60) as the first
    /// (+0x72 points at +0x5c), state 1 grows it (not paused) by +0x74 random segments a frame (each turned by a
    /// random pitch / yaw (0x121b64) through the frame +0x10..+0x30, length around +0x64) until +0x70 points (then
    /// a last one 100 along, state 0xf0, the fade step +0x6c = +0x68 / +0x76), state 0xf0 fades (+0x68) for +0x76
    /// frames (1 when done); drawn each frame (0x1a8c3c). 0 while it lasts.
    pub(crate) fn f_1a891c(&mut self, a0: u32) -> u32 {
        let s0 = a0;
        let state = self.ram.ri32(s0 + 0x50);
        let grow = if state == 1 {
            true
        } else if state < 2 {
            if state != 0 {
                return 0;
            }
            let v0 = if self.ram.ri16(PAUSE) != 0 {
                self.ram.r32(s0 + 0x50)
            } else {
                self.w3a_copy(self.ram.r32(s0 + 0x5c), self.ram.r32(s0 + 0x58) + 0x60);
                let n = self.ram.r16(s0 + 0x72).wrapping_add(1);
                self.ram.w16(s0 + 0x72, n);
                self.ram.w32(s0 + 0x50, 1);
                1
            };
            if v0 == 0 {
                return 0;
            }
            true
        } else if state == 0xf0 {
            false
        } else {
            return 0;
        };
        if grow {
            if self.ram.ri16(PAUSE) == 0 && self.ram.ri16(s0 + 0x74) > 0 {
                let sp = frame_enter(&mut self.ram, 0x20);
                let mut s1: i32 = 0;
                loop {
                    self.w3a_sq(sp, [0.0, 0.0, 0.0, 1.0]);
                    let x = self.w3a_rand_f(120.0, -60.0);
                    self.ram.wf32(sp, x);
                    let y = self.w3a_rand_f(360.0, -180.0);
                    self.ram.wf32(sp + 4, y);
                    self.f_121b64(sp, sp);
                    let r0 = self.w3a_lq(s0 + 0x10);
                    let r1 = self.w3a_lq(s0 + 0x20);
                    let r2 = self.w3a_lq(s0 + 0x30);
                    let p = self.w3a_lq(sp);
                    let o: [f32; 4] = std::array::from_fn(|c| (r0[c] * p[0] + r1[c] * p[1]) + r2[c] * p[2]);
                    self.w3a_sq(sp, o);
                    let d = vnorm(self.w3a_lq(sp));
                    self.w3a_sq(sp + 0x10, d);
                    let len = self.ram.rf32(s0 + 0x64);
                    let half = len * 0.5;
                    let r = self.f_1ebc38() as i32 as f32;
                    let f2 = half + (len - half) * r * RAND_SCALE;
                    let d = vscale3(self.w3a_lq(sp + 0x10), f2);
                    self.w3a_sq(sp, d);
                    let at = ((self.ram.ri16(s0 + 0x72) as i32 as u32) << 4).wrapping_add(self.ram.r32(s0 + 0x5c));
                    let p = vadd(self.w3a_lq(at.wrapping_sub(0x10)), self.w3a_lq(sp));
                    self.w3a_sq(at, p);
                    let n = self.ram.r16(s0 + 0x72).wrapping_add(1);
                    self.ram.w16(s0 + 0x72, n);
                    let v1 = n as i16 as i32;
                    s1 += 1;
                    if v1 >= self.ram.ri16(s0 + 0x70) as i32 {
                        let d = vscale3(self.w3a_lq(sp + 0x10), 100.0);
                        self.w3a_sq(sp, d);
                        let base = ((v1 as u32) << 4).wrapping_add(self.ram.r32(s0 + 0x5c));
                        let p = vadd(self.w3a_lq(base.wrapping_sub(0x20)), self.w3a_lq(sp));
                        self.w3a_sq(base.wrapping_sub(0x10), p);
                        self.ram.w32(s0 + 0x50, 0xf0);
                        let f = ps2_div(self.ram.rf32(s0 + 0x68), self.ram.ri16(s0 + 0x76) as f32);
                        self.ram.wf32(s0 + 0x6c, f);
                        break;
                    }
                    if s1 >= self.ram.ri16(s0 + 0x74) as i32 {
                        break;
                    }
                }
                frame_leave(&mut self.ram, sp, 0x20);
            }
            self.f_1a8c3c(s0);
            return 0;
        }
        if self.ram.ri16(PAUSE) == 0 {
            let f = self.ram.rf32(s0 + 0x68) - self.ram.rf32(s0 + 0x6c);
            self.ram.wf32(s0 + 0x68, f);
            let n = self.ram.r16(s0 + 0x76).wrapping_sub(1);
            self.ram.w16(s0 + 0x76, n);
            if (n as i16) < 0 {
                return 1;
            }
        }
        self.f_1a8c3c(s0);
        0
    }

    /// 0x1a8c3c: the streamer drawn: a textured, blended triangle strip (PRIM 0x154, the texture +0x54's +0x2c,
    /// the colour the integers of +0x58's +0x70 with its alpha times the fade +0x68) through its +0x72 points
    /// (+0x5c), each widened by +0x60 across (the direction to the next point x the camera's direction 0x1f4510),
    /// the texture's u alternating between the rectangle's left and a point by +0x64 (+0x58's rectangle), v across.
    /// Ported as its effect on the GS (GFX.md): the packet bookkeeping is left out.
    pub(crate) fn f_1a8c3c(&mut self, a0: u32) {
        let s4 = a0;
        let sp = frame_enter(&mut self.ram, 0x90);
        let tex_entry = self.ram.r32(self.ram.r32(s4 + 0x54) + 0x2c);
        self.w3a_copy(sp + 0x30, self.ram.r32(s4 + 0x58) + 0x70);
        let a = self.ram.rf32(sp + 0x3c) * self.ram.rf32(s4 + 0x68);
        self.ram.wf32(sp + 0x3c, a);
        let col = vftoi0(self.w3a_lq(sp + 0x30));
        for (k, c) in col.iter().enumerate() {
            self.ram.wi32(sp + 4 * k as u32, *c);
        }
        let tex0 = self.w3a_tex0(tex_entry, false);
        let c = (self.ram.r32(sp + 4) << 8) | self.ram.r32(sp) | (self.ram.r32(sp + 8) << 16) | (self.ram.r32(sp + 0xc) << 24);
        let rgbaq = c as i32 as i64 as u64;
        let n = self.ram.ri16(s4 + 0x72) as i32;
        let rec = self.ram.r32(s4 + 0x58);
        let mut s2 = self.ram.r32(rec + 8) << 4;
        let s3i = s2.wrapping_add(self.ram.r32(rec + 0x10)) << 4;
        let k = self.ram.rf32(s4 + 0x64) / 120.0;
        let mut s3 = ((s3i as i32 as f32) * k) as i32 as u32;
        let v = self.ram.r32(rec + 0xc) << 4;
        let dv = self.ram.r32(rec + 0x14) << 4;
        let cam = vnorm(self.w3a_lq(CAMERA_DIR));
        self.w3a_sq(sp + 0x60, cam);
        let mut hist: u32 = 0;
        let mut idx: u32 = 0;
        let mut verts: Vec<(u64, [u32; 4])> = Vec::new();
        let mut s7: i32 = 0;
        while s7 < n - 1 {
            let p = (idx << 4).wrapping_add(self.ram.r32(s4 + 0x5c));
            let d = vsub(self.w3a_lq(p), self.w3a_lq(p.wrapping_add(0x10)));
            self.w3a_sq(sp + 0x30, d);
            let d = vnorm(self.w3a_lq(sp + 0x30));
            self.w3a_sq(sp + 0x30, d);
            let d = vcross(self.w3a_lq(sp + 0x30), self.w3a_lq(sp + 0x60));
            self.w3a_sq(sp + 0x30, d);
            let d = vnorm(self.w3a_lq(sp + 0x30));
            self.w3a_sq(sp + 0x30, d);
            self.w3a_ribbon_sides(sp, s4, idx);
            self.w3a_ribbon_pair(sp, &mut hist, s2, v, dv, &mut verts);
            std::mem::swap(&mut s2, &mut s3);
            idx += 1;
            s7 += 1;
        }
        self.w3a_ribbon_sides(sp, s4, idx);
        let u = ((self.ram.r32(rec + 0x10) << 1).wrapping_add(self.ram.r32(rec + 8))) << 4;
        self.w3a_ribbon_pair(sp, &mut hist, u, v, dv, &mut verts);
        frame_leave(&mut self.ram, sp, 0x90);
        self.w3a_strip(0x154, tex0, rgbaq, tex_entry, &verts);
    }

    /// The streamer's two sides at its point `idx` (0x1a8c3c): the across direction (sp + 0x30) times +0x60 and
    /// minus it, plus the point, into sp + 0x40 / sp + 0x50.
    fn w3a_ribbon_sides(&mut self, sp: u32, s4: u32, idx: u32) {
        let w = self.ram.rf32(s4 + 0x60);
        let p = vscale3(self.w3a_lq(sp + 0x30), w);
        self.w3a_sq(sp + 0x40, p);
        let p = vscale3(self.w3a_lq(sp + 0x30), -w);
        self.w3a_sq(sp + 0x50, p);
        let at = (idx << 4).wrapping_add(self.ram.r32(s4 + 0x5c));
        let p = vadd(self.w3a_lq(sp + 0x40), self.w3a_lq(at));
        self.w3a_sq(sp + 0x40, p);
        let at = (idx << 4).wrapping_add(self.ram.r32(s4 + 0x5c));
        let p = vadd(self.w3a_lq(sp + 0x50), self.w3a_lq(at));
        self.w3a_sq(sp + 0x50, p);
    }
}

// ---- the effect commands 0..6 (the table at 0x1f7510: 0x191f2c .. 0x1940d0)

impl Machine {
    /// The effect object's integer register `k` (+0x50 + 4 k).
    fn w3a_ireg(o: u32, k: u32) -> u32 {
        o.wrapping_add(0x50).wrapping_add(k << 2)
    }

    /// The effect object's float register `k` (+0x60 + 4 k).
    fn w3a_freg(o: u32, k: u32) -> u32 {
        o.wrapping_add(0x60).wrapping_add(k << 2)
    }

    /// The effect object's pointer register `k` (+0x70 + 4 k).
    fn w3a_areg(o: u32, k: u32) -> u32 {
        o.wrapping_add(0x70).wrapping_add(k << 2)
    }

    /// The effect object's vector register `k` (+0x10 + 16 k).
    fn w3a_vreg(o: u32, k: u32) -> u32 {
        (k << 4).wrapping_add(o).wrapping_add(0x10)
    }

    /// A new effect object (task update 0x190aa8, priority `prio`, 0x100 bytes) of the kind `kind`: cleared, its
    /// state 0; 0 when no task was free.
    fn w3a_spawn(&mut self, prio: u32, kind: u32) -> u32 {
        let s = self.f_1248ac(prio, 0x0019_0aa8, 0x100);
        if s == 0 {
            return 0;
        }
        self.f_1ebac8(s, 0, 0x100);
        self.ram.w32(s, kind);
        self.ram.w32(s + 4, 0);
        s
    }

    /// The new object `s` given the owner (+0xa4) and id (+0xa0) of the object `o` that started it.
    fn w3a_spawn_link(&mut self, o: u32, s: u32) {
        self.ram.w32(s + 0xa4, self.ram.r32(o + 0xa4));
        self.ram.w32(s + 0xa0, self.ram.r32(o + 0xa0));
    }

    /// An empty animator list at `h` (its word 1, both links itself).
    fn w3a_list_init(&mut self, h: u32) {
        self.ram.w32(h, 1);
        self.ram.w32(h + 4, h);
        self.ram.w32(h + 8, h);
    }

    /// One command run for the object `o` from its +0xd0 (0x191f2c's blocks).
    fn w3a_run_one(&mut self, o: u32) {
        let d = self.ram.r32(o + 0xd0);
        let i = self.ram.r32(d);
        self.ram.w32(o + 0xd0, d.wrapping_add(4));
        let f = self.ram.r32(CMD_TABLE.wrapping_add(i << 2));
        self.w3a_cmd(f, o);
    }

    /// 0x191f2c: effect command 0, the flow: by its sub-command (the next word): 0 end (state 0xf0, the per-frame
    /// commands and the block cleared; 1), 1 yield (1), 2 wait n frames (1), 3 / 34 a block of commands repeated
    /// (count inline / from a register; with a wait between repeats, one pass a frame), 4 / 5 the per-frame commands
    /// set / cleared, 6 / 7 end after this frame (1), 8 jump, 9 / 32 a jump table indexed by +0xc / a register,
    /// 10 / 11 / 12 a counted loop (set inline / from a register, count down and jump), 13 the animator list
    /// emptied, 14 / 15 / 16 / 29 / 33 a child effect object started (14 with models of a fighter (0x17290c, kind 1),
    /// 15 / 16 with a particle buffer (kind 2), 29 a unique one in the 0x1f7550 slots (kind 6), 33 a plain one (kind
    /// 4)), 17 the child given this object's position and registers, 18..21 jumps on the result +0xa8 (zero,
    /// non-zero, positive, negative skip), 22 / 24 wait a register's / a random number of frames (1), 23 break out of
    /// a block, 25 the child's task removed (0x124cf4), 26 / 27 / 28 tasks reordered (0x124fa4 / 0x124fd4), 30
    /// particles started (task 0x1a5ca0), 31 +8 / +0xc set. 0 unless noted.
    pub(crate) fn f_191f2c(&mut self, a0: u32) -> u32 {
        let s3 = a0;
        let p0 = self.ram.r32(s3 + 0xd0);
        let sub = self.ram.r32(p0);
        let p = p0.wrapping_add(4);
        self.ram.w32(s3 + 0xd0, p);
        let rel = |m: &Machine, a: u32| m.ram.r32(a).wrapping_add(a);
        let skip8 = |m: &mut Machine| {
            let d = m.ram.r32(s3 + 0xd0).wrapping_add(8);
            m.ram.w32(s3 + 0xd0, d);
        };
        let jump = |m: &mut Machine| {
            let d = m.ram.r32(s3 + 0xd0);
            let t = m.ram.r32(d).wrapping_add(d);
            m.ram.w32(s3 + 0xd0, t);
            m.ram.w32(s3 + 0xc4, 0);
        };
        match sub {
            0 => {
                self.ram.w32(s3 + 4, 0xf0);
                self.ram.w32(s3 + 0xd4, 0);
                self.ram.w32(s3 + 0xc4, 0);
                1
            }
            1 => {
                skip8(self);
                1
            }
            2 => {
                self.ram.w32(s3 + 0xcc, self.ram.r32(p));
                self.ram.w32(s3 + 0xd0, p.wrapping_add(8));
                1
            }
            3 => {
                let n = self.ram.ri16(p.wrapping_add(2)) as i32 as u32;
                self.w3a_block(s3, p, n)
            }
            34 => {
                let k = self.ram.ri16(p.wrapping_add(2)) as i32 as u32;
                let n = self.ram.r32(Self::w3a_ireg(s3, k));
                self.w3a_block(s3, p, n)
            }
            4 => {
                self.ram.w32(s3 + 0xd4, rel(self, p));
                self.ram.w32(s3 + 0xd0, p.wrapping_add(8));
                0
            }
            5 => {
                self.ram.w32(s3 + 0xd4, 0);
                skip8(self);
                0
            }
            6 | 7 => {
                self.ram.w32(s3 + 0xd4, 0);
                self.ram.w32(s3 + 4, 0xf0);
                skip8(self);
                1
            }
            8 => {
                jump(self);
                0
            }
            9 | 32 => {
                let (n, idx) = if sub == 9 { (self.ram.ri32(p), self.ram.ri32(s3 + 0xc)) } else { (self.ram.ri32(p.wrapping_add(4)), self.ram.ri32(Self::w3a_ireg(s3, self.ram.r32(p)))) };
                self.ram.w32(s3 + 0xd0, p.wrapping_add(8));
                let mut a1 = p.wrapping_add(8);
                if idx >= 0 {
                    let mut v = n.wrapping_sub(1);
                    if v >= idx {
                        v = idx;
                    }
                    a1 = a1.wrapping_add((v as u32) << 4);
                }
                self.ram.w32(s3 + 0xd0, a1);
                self.ram.w32(s3 + 0xd0, self.ram.r32(a1).wrapping_add(p));
                self.ram.w32(s3 + 0xc4, 0);
                0
            }
            10 => {
                self.ram.w32(s3 + 0xc0, self.ram.r32(p));
                skip8(self);
                0
            }
            11 => {
                self.ram.w32(s3 + 0xc0, self.ram.r32(Self::w3a_ireg(s3, self.ram.r32(p))));
                skip8(self);
                0
            }
            12 => {
                let c = self.ram.r32(s3 + 0xc0).wrapping_sub(1);
                self.ram.w32(s3 + 0xc0, c);
                if c as i32 == -1 {
                    skip8(self);
                } else {
                    self.ram.w32(s3 + 0xd0, rel(self, p));
                }
                0
            }
            13 => {
                self.w3a_list_init(s3 + 0xe8);
                skip8(self);
                0
            }
            14 => self.w3a_spawn_models(s3, p),
            15 | 16 => {
                let s5 = rel(self, p);
                let s2 = self.ram.r32(Self::w3a_areg(s3, self.ram.r32(p.wrapping_add(4))));
                let v1 = if sub == 15 { self.ram.ri32(p.wrapping_add(8)) } else { self.ram.ri32(Self::w3a_ireg(s3, self.ram.r32(p.wrapping_add(8)))) };
                let s0: u32 = if v1 > 0 {
                    if v1 < 0x201 {
                        v1 as u32
                    } else {
                        0x200
                    }
                } else {
                    1
                };
                let s4 = self.ram.r32(p.wrapping_add(0xc));
                self.ram.w32(s3 + 0xd0, p.wrapping_add(0x18));
                let s1 = self.w3a_spawn(0x19, 2);
                if s1 == 0 {
                    self.ram.w32(s3 + 0xa8, 0);
                    return 0;
                }
                self.ram.w32(s1 + 0xd8, s2);
                self.w3a_spawn_link(s3, s1);
                self.ram.w32(s1 + 0xdc, s0);
                self.ram.w32(s1 + 0xd0, s5);
                self.w3a_list_init(s1 + 0xe8);
                let n = self.ram.r32(s1 + 0xdc);
                let size = (n << 7).wrapping_add(s4.wrapping_mul(n).wrapping_add(0xf) & !0xf);
                let b = self.f_123544(POOL, size);
                self.ram.w32(s1 + 0xe4, b);
                let a2 = self.ram.r32(s1 + 0xdc) << 7;
                self.ram.w32(s1 + 0xbc, a2.wrapping_add(b));
                self.f_1ebac8(b, 0, a2);
                self.ram.w32(s3 + 0xa8, 1);
                self.ram.w32(s3 + 0xac, s1);
                0
            }
            17 => {
                self.ram.w32(s3 + 0xd0, p.wrapping_add(8));
                let c = self.ram.r32(s3 + 0xac);
                if c == 0 {
                    return 0;
                }
                self.ram.w32(c + 8, self.ram.r32(s3 + 8));
                self.ram.w32(c + 0xc, self.ram.r32(s3 + 0xc));
                for off in (0x10..=0x90).step_by(0x10) {
                    self.w3a_copy(c + off, s3 + off);
                }
                0
            }
            18..=21 => {
                let r = self.ram.ri32(s3 + 0xa8);
                let take = match sub {
                    18 => r == 0,
                    19 => r != 0,
                    20 => r > 0,
                    _ => r < 0,
                };
                if take {
                    jump(self);
                } else {
                    skip8(self);
                }
                0
            }
            22 => {
                self.ram.w32(s3 + 0xcc, self.ram.r32(Self::w3a_ireg(s3, self.ram.r32(p))));
                self.ram.w32(s3 + 0xd0, p.wrapping_add(8));
                1
            }
            23 => {
                skip8(self);
                self.ram.w32(s3 + 0xc4, 0);
                self.ram.w32(s3 + 0xc8, 0);
                0
            }
            24 => {
                let r = self.f_1ebc38();
                let a0 = self.ram.r32(s3 + 0xd0);
                let lo = self.ram.ri32(a0);
                let mut v = self.ram.ri32(a0 + 4).wrapping_sub(lo).wrapping_mul((r & 0x7fff) as i32);
                if v < 0 {
                    v = v.wrapping_add(0x7fff);
                }
                self.ram.wi32(s3 + 0xcc, (v >> 15).wrapping_add(lo));
                self.ram.w32(s3 + 0xd0, a0.wrapping_add(8));
                1
            }
            25 => {
                skip8(self);
                self.f_124cf4(self.ram.r32(s3 + 0xac));
                0
            }
            26 | 27 => {
                let who = if self.ram.r32(p.wrapping_add(4)) == 0 { s3 } else { self.ram.r32(s3 + 0xac) };
                let to = self.ram.r32(Self::w3a_areg(s3, self.ram.r32(p)));
                if sub == 26 {
                    self.f_124fa4(who, to);
                } else {
                    self.f_124fd4(who, to);
                }
                skip8(self);
                0
            }
            28 => {
                let to = self.ram.r32(Self::w3a_areg(s3, self.ram.r32(p)));
                self.f_124fa4(self.ram.r32(s3 + 0xac), to);
                let c = self.ram.r32(s3 + 0xac);
                let v = self.ram.r32(c) | 0x100;
                self.ram.w32(c, v);
                skip8(self);
                0
            }
            29 => self.w3a_spawn_unique(s3, p),
            30 => self.w3a_spawn_particles(s3, p),
            31 => {
                self.ram.w32(s3 + 8, self.ram.r32(p));
                self.ram.w32(s3 + 0xc, self.ram.r32(p.wrapping_add(4)));
                skip8(self);
                0
            }
            33 => {
                let s0 = self.w3a_spawn(0x19, 4);
                if s0 != 0 {
                    self.w3a_spawn_link(s3, s0);
                    let d = self.ram.r32(s3 + 0xd0);
                    self.ram.w32(s0 + 0xd0, self.ram.r32(d).wrapping_add(d));
                    self.w3a_list_init(s0 + 0xe8);
                    self.ram.w32(s3 + 0xa8, 1);
                    self.ram.w32(s3 + 0xac, s0);
                } else {
                    self.ram.w32(s3 + 0xa8, 0);
                }
                skip8(self);
                0
            }
            _ => 0,
        }
    }

    /// 0x191f2c's sub-commands 3 / 34, a block (at `p`: s16 its commands' count, s16 the repeat count (when +0xc8 is
    /// 0, `count` sets it), s16 the wait, then the commands; +0xc4 the block's start for the repeats). With a wait:
    /// one pass now (a command clearing +0xc4 breaks out: 1), then +0xc8 counted down (not done: back to the block's
    /// start) and the wait set (1); without: all the repeats now (0).
    fn w3a_block(&mut self, s3: u32, p: u32, count: u32) -> u32 {
        self.ram.w32(s3 + 0xc4, p.wrapping_sub(8));
        let s2 = self.ram.ri16(p) as i32;
        self.ram.w32(s3 + 0xd0, p.wrapping_add(2));
        if self.ram.r32(s3 + 0xc8) == 0 {
            self.ram.w32(s3 + 0xc8, count);
        }
        self.ram.w32(s3 + 0xd0, p.wrapping_add(4));
        let s1 = self.ram.ri16(p.wrapping_add(4)) as i32;
        if s1 != 0 {
            self.ram.w32(s3 + 0xd0, p.wrapping_add(8));
            let mut s0 = s2;
            while s0 > 0 {
                self.w3a_run_one(s3);
                if self.ram.r32(s3 + 0xc4) == 0 {
                    return 1;
                }
                s0 -= 1;
            }
            let c = self.ram.r32(s3 + 0xc8).wrapping_sub(1);
            self.ram.w32(s3 + 0xc8, c);
            if c != 0 {
                self.ram.w32(s3 + 0xd0, self.ram.r32(s3 + 0xc4));
            }
            self.ram.wi32(s3 + 0xcc, s1);
            return 1;
        }
        let s4 = self.ram.r32(s3 + 0xd0).wrapping_add(4);
        self.ram.w32(s3 + 0xd0, s4);
        if self.ram.ri32(s3 + 0xc8) <= 0 {
            return 0;
        }
        loop {
            self.ram.w32(s3 + 0xd0, s4);
            let mut s0 = s2;
            while s0 > 0 {
                self.w3a_run_one(s3);
                s0 -= 1;
            }
            let c = self.ram.ri32(s3 + 0xc8).wrapping_sub(1);
            self.ram.wi32(s3 + 0xc8, c);
            if c <= 0 {
                break;
            }
        }
        0
    }

    /// 0x191f2c's sub-command 14: a child effect object (kind 1) with up to n model objects of the fighter in a
    /// pointer register taken (0x17290c, each flagged 0x100); each gets a model node of its own in one pool block
    /// (+0xe0: 0x18-byte entries (+0 0, +4 the model object, +8 its node, +0x10 / +0x14 its matrices), the per-model
    /// data (+0xbc), then each node with its parts (0x1786b0) and matrices, linked (0x16e510) and set up (0x105054)).
    /// The model objects' list is a stack array (alloca) in the program.
    fn w3a_spawn_models(&mut self, s3: u32, p: u32) -> u32 {
        let s2c = self.ram.r32(p).wrapping_add(p);
        let s1 = self.ram.r32(Self::w3a_areg(s3, self.ram.r32(p.wrapping_add(4))));
        let s0 = self.ram.ri32(p.wrapping_add(8));
        let fp0 = self.ram.r32(p.wrapping_add(0xc));
        let n = if s0 > 0 { (((((s0 as u32) << 5) >> 3) + 0xf) >> 4) << 4 } else { 0 };
        let arr = frame_enter(&mut self.ram, n);
        self.ram.w32(s3 + 0xd0, p.wrapping_add(0x18));
        let mut s5: i32 = 0;
        while s5 < s0 {
            let v = self.f_17290c(s1, 0xffff_ffff);
            self.ram.w32(arr + ((s5 as u32) << 2), v);
            if v == 0 {
                break;
            }
            let f = self.ram.r32(v) | 0x100;
            self.ram.w32(v, f);
            s5 += 1;
        }
        let s4 = if s5 == 0 { 0 } else { self.w3a_spawn(0x19, 1) };
        if s4 == 0 {
            self.ram.w32(s3 + 0xa8, 0);
            frame_leave(&mut self.ram, arr, n);
            return 0;
        }
        self.ram.w32(s4 + 0xd8, s1);
        self.w3a_spawn_link(s3, s4);
        self.ram.wi32(s4 + 0xdc, s5);
        self.ram.w32(s4 + 0xd0, s2c);
        self.w3a_list_init(s4 + 0xe8);
        let v0 = self.ram.r32(self.ram.r32(s4 + 0xd8) + 0x1c);
        let mut s6 = self.ram.r32(v0 + 0x1c);
        if s6 == 0 {
            s6 = self.ram.r32(v0 + 0xc);
        }
        let s7 = s6.wrapping_add(self.ram.r32(self.ram.r32(self.ram.r32(s4 + 0xd8) + 0x1c) + 0x24));
        let dc = self.ram.r32(s4 + 0xdc);
        let a2 = (dc.wrapping_mul(0x18).wrapping_add(0xf) & !0xf).wrapping_add(fp0.wrapping_mul(dc).wrapping_add(0xf) & !0xf);
        let v1 = s6.wrapping_mul(0xb0).wrapping_add((s7 << 6).wrapping_add(0xc0));
        let a1 = (s6 << 5).wrapping_add(v1).wrapping_mul(dc);
        let e0 = self.f_123544(POOL, a2.wrapping_add(a1));
        self.ram.w32(s4 + 0xe0, e0);
        let dc = self.ram.r32(s4 + 0xdc);
        let bc = (dc.wrapping_mul(0x18).wrapping_add(0xf) & !0xf).wrapping_add(e0);
        self.ram.w32(s4 + 0xbc, bc);
        let mut s2 = (fp0.wrapping_mul(dc).wrapping_add(0xf) & !0xf).wrapping_add(bc);
        let fp8 = s6.wrapping_mul(0xb0);
        let fpc = s7 << 6;
        let s7b = s6 << 4;
        let mut i: i32 = 0;
        while i < self.ram.ri32(s4 + 0xdc) {
            let s1n = s2;
            let off = (i as u32).wrapping_mul(0x18);
            let ent = |m: &Machine| m.ram.r32(s4 + 0xe0).wrapping_add(off);
            let e = ent(self);
            self.ram.w32(e, 0);
            let e = ent(self);
            self.ram.w32(e + 4, self.ram.r32(arr + ((i as u32) << 2)));
            let e = ent(self);
            self.ram.w32(e + 8, s2);
            self.f_16e510(s2);
            self.f_16e6fc(s2);
            self.ram.w32(s2, 0);
            let e = ent(self);
            self.ram.w32(s2 + 0x10, self.ram.r32(e + 4));
            let parts = s2 + 0xc0;
            self.ram.w32(s2 + 0x14, parts);
            self.ram.w32(s2 + 0x1c, fp8.wrapping_add(parts));
            self.ram.w32(s2 + 0x18, 0);
            self.ram.w32(s2 + 0xb0, 0);
            self.ram.w32(s2 + 0xb4, 0);
            self.f_1786b0(parts, s6);
            let e = ent(self);
            self.ram.w32(e + 0x10, fpc.wrapping_add(self.ram.r32(s2 + 0x1c)));
            let e = ent(self);
            self.ram.w32(e + 0x14, s7b.wrapping_add(self.ram.r32(e + 0x10)));
            let e = ent(self);
            s2 = s7b.wrapping_add(self.ram.r32(e + 0x14));
            self.f_105054(self.ram.r32(e + 4), self.ram.r32(s1n + 0x1c));
            i += 1;
        }
        self.ram.w32(s3 + 0xa8, 1);
        self.ram.w32(s3 + 0xac, s4);
        frame_leave(&mut self.ram, arr, n);
        0
    }

    /// 0x191f2c's sub-command 29: a unique child effect object (kind 6, priority inline) in the eight slots of the
    /// group (inline, < 0: this object's id) at 0x1f7550: when one there already has the key (+8) the result is -1
    /// (+0x9c it), when all are taken 0; else it is started in the first free slot with its key, +0xc, a pointer
    /// register, its group and slot (1).
    fn w3a_spawn_unique(&mut self, s3: u32, p: u32) -> u32 {
        let s1 = p;
        let s7 = self.ram.r32(s1 + 4);
        let mut s2 = self.ram.r32(s1 + 8);
        let prio = self.ram.r32(s1 + 0xc);
        let s4 = self.ram.r32(s1 + 0x10);
        let s6 = self.ram.r32(s1 + 0x14);
        self.ram.w32(s3 + 0xd0, s1 + 0x18);
        if (s2 as i32) < 0 {
            s2 = self.ram.r32(s3 + 0xa0);
        }
        let mut found_free = false;
        let mut s5: u32 = 0;
        let mut taken = 0;
        for v1 in 0..8u32 {
            let s0 = self.ram.r32((v1 << 2).wrapping_add(s2 << 5).wrapping_add(0x001f_7550));
            if s0 != 0 {
                taken += 1;
                if self.ram.r32(s0 + 8) == s4 {
                    self.ram.wi32(s3 + 0xa8, -1);
                    self.ram.w32(s3 + 0x9c, s0);
                    return 0;
                }
            } else if !found_free {
                s5 = v1;
                found_free = true;
            }
        }
        if taken == 8 {
            self.ram.w32(s3 + 0xa8, 0);
            return 0;
        }
        let s0 = self.w3a_spawn(prio, 6);
        if s0 == 0 {
            self.ram.w32(s3 + 0xa8, 0);
            return 0;
        }
        self.w3a_spawn_link(s3, s0);
        self.ram.w32(s0 + 0xd0, self.ram.r32(s1).wrapping_add(s1));
        self.w3a_list_init(s0 + 0xe8);
        self.ram.w32((s5 << 2).wrapping_add(s2 << 5).wrapping_add(0x001f_7550), s0);
        self.ram.w32(s0 + 8, s4);
        self.ram.w32(s0 + 0xc, s6);
        self.ram.w32(s0 + 0x70, self.ram.r32(Self::w3a_areg(s3, s7)));
        self.ram.w32(s0 + 0x58, s2);
        self.ram.w32(s0 + 0x5c, s5);
        self.ram.w32(s3 + 0xa8, 1);
        self.ram.w32(s3 + 0xac, s0);
        self.ram.w32(s3 + 0x9c, s0);
        0
    }

    /// 0x191f2c's sub-command 30: particle emitters (task 0x1a5ca0, 0x80 bytes) started for one model node (or all
    /// of them, the index < 0): each with the start / end vectors of two vector registers, its counts, sizes (+0x60,
    /// +0x64), the integer register it follows (or its own +0x78), a buffer of points from the pool and the node's
    /// part (+0xe0's model, or +0xe4's particle) at +0x48; the result 1 when any was started.
    fn w3a_spawn_particles(&mut self, s3: u32, p: u32) -> u32 {
        let fp10 = self.ram.ri8(p) as i32;
        let mut s1 = self.ram.ri8(p + 1) as i32;
        let fp14 = self.ram.ri8(p + 2) as i32;
        let fp18 = self.ram.ri8(p + 3) as i32;
        let s6 = self.ram.ri16(p + 4) as i32;
        let v1 = self.ram.ri16(p + 6) as i32 as u32;
        let a0 = self.ram.ri16(p + 8) as i32 as u32;
        let fp1c = self.ram.ri16(p + 0xa) as i32;
        let fp20 = self.ram.ri16(p + 0xc) as i32;
        let s7 = self.ram.ri16(p + 0xe) as i32;
        let f21 = self.ram.rf32(p + 0x10);
        let f20 = self.ram.rf32(p + 0x14);
        self.ram.w32(s3 + 0xd0, p + 0x18);
        let s5 = if s1 < 0 {
            s1 = 0;
            self.ram.ri32(s3 + 0xdc)
        } else {
            s1 + 1
        };
        self.ram.w32(s3 + 0xa8, 0);
        if s1 >= s5 {
            return 0;
        }
        let s4 = Self::w3a_vreg(s3, v1);
        let s2 = Self::w3a_vreg(s3, a0);
        let fp24 = Self::w3a_ireg(s3, s7 as u32);
        while s1 < s5 {
            let s0 = self.f_1248ac(0x19, 0x001a_5ca0, 0x80);
            if s0 != 0 {
                self.f_1ebac8(s0, 0, 0x80);
                self.w3a_copy(s0 + 0x20, s4);
                self.w3a_copy(s0 + 0x30, s2);
                self.ram.wi32(s0 + 0x40, fp14);
                self.ram.w32(s0 + 0x44, 0);
                self.ram.wi32(s0 + 0x50, fp18.wrapping_mul(s6));
                self.ram.wi32(s0 + 0x58, s6);
                self.ram.wf32(s0 + 0x60, f21);
                self.ram.wf32(s0 + 0x64, f20);
                self.ram.wf32(s0 + 0x68, 1.0);
                self.ram.wi32(s0 + 0x6c, fp1c);
                self.ram.wi32(s0 + 0x70, fp20);
                self.ram.w32(s0 + 0x74, if s7 >= 0 { fp24 } else { s0 + 0x78 });
                let b = self.f_123544(POOL, self.ram.r32(s0 + 0x50) << 4);
                self.ram.w32(s0 + 0x4c, b);
                let part = if fp10 == 0 {
                    let e = self.ram.r32(s3 + 0xe0).wrapping_add((s1 as u32).wrapping_mul(0x18));
                    self.ram.r32(e + 8).wrapping_add(0xa0)
                } else {
                    ((s1 as u32) << 7).wrapping_add(self.ram.r32(s3 + 0xe4)).wrapping_add(0x60)
                };
                self.ram.w32(s0 + 0x48, part);
                self.ram.w32(s3 + 0xa8, 1);
            }
            s1 = (s1 + 1) as i16 as i32;
        }
        0
    }

    /// 0x192e6c: effect command 1, misc: 0 skip an inline string (to 16 bytes), 1 the result +0xa8 the inline mask
    /// and the word 0x1f4204, 2 a sound (0x1c5128: bank 0x300, the number inline, with the object's id - 1 or an
    /// inline value as its high part when the number's kind is 0x200; the program also passes 0x7f00 and 0, which
    /// the port's 0x1c5128 does not take), 3 / 4 "effect00" / "effect01" printed. 0.
    pub(crate) fn f_192e6c(&mut self, a0: u32) -> u32 {
        let s0 = a0;
        let p0 = self.ram.r32(s0 + 0xd0);
        let sub = self.ram.r32(p0);
        let p = p0.wrapping_add(4);
        self.ram.w32(s0 + 0xd0, p);
        match sub {
            0 => {
                let n = self.f_1ec4d8(p);
                let d = self.ram.r32(s0 + 0xd0);
                self.ram.w32(s0 + 0xd0, n.wrapping_add(d).wrapping_add(0xf) & !0xf);
            }
            1 => {
                let v = self.ram.r32(0x001f_4204) & self.ram.r32(p);
                self.ram.w32(s0 + 0xa8, v);
                self.ram.w32(s0 + 0xd0, p.wrapping_add(8));
            }
            2 => {
                let a2 = self.ram.r32(p.wrapping_add(4));
                let n = if a2 & 0xf00 == 0x200 {
                    let hi = if self.ram.ri32(p) < 0 { self.ram.r32(s0 + 0xa0).wrapping_sub(1) } else { self.ram.r32(p) };
                    (hi << 8).wrapping_add(a2)
                } else {
                    a2
                };
                self.f_1c5128(0x300, n);
                let d = self.ram.r32(s0 + 0xd0).wrapping_add(8);
                self.ram.w32(s0 + 0xd0, d);
            }
            3 | 4 => {
                self.ram.w32(s0 + 0xd0, p.wrapping_add(8));
                self.f_1ebbd8(if sub == 3 { 0x0020_5c48 } else { 0x0020_5c58 });
            }
            _ => {}
        }
        0
    }

    /// 0x192fdc: effect command 2, the vector registers (+0x10 + 16 k): 0 set inline, 1 random between two inline
    /// floats per component, 2 negated, 3 / 4 stored to / loaded from the globals at 0x1f4070, 5 a matrix's position
    /// (pointer register + 0x30), 6 half a matrix's position (the program sums two first and then overwrites it),
    /// 7 / 8 / 9 sum / difference / product, 10 divided by an inline float, 11 normalised, 12 / 13 scaled by a float
    /// register (xyzw / xyz), 14 / 15 / 16 one component set / scaled inline / by a float register, 17 / 18 a
    /// linear mix (xyzw / xyz), 19 / 20 a fighter's bone position (0x19068c), 21 / 22 a direction from two angles
    /// (inline / registers, 0x121b64) through a bone's matrix, 23 the camera's direction normalised. 0.
    pub(crate) fn f_192fdc(&mut self, a0: u32) -> u32 {
        let sp = frame_enter(&mut self.ram, 0x30);
        self.w3a_vector_cmd(a0, sp);
        frame_leave(&mut self.ram, sp, 0x30);
        0
    }

    /// The body of 0x192fdc, `sp` its 0x30-byte stack buffer.
    fn w3a_vector_cmd(&mut self, s4: u32, sp: u32) {
        let p0 = self.ram.r32(s4 + 0xd0);
        let sub = self.ram.r32(p0);
        let p = p0.wrapping_add(4);
        self.ram.w32(s4 + 0xd0, p);
        let v = |k: u32| Self::w3a_vreg(s4, k);
        let h = |m: &Machine, off: u32| m.ram.ri16(p.wrapping_add(off)) as i32 as u32;
        let w = |m: &Machine, off: u32| m.ram.r32(p.wrapping_add(off));
        let comp = |m: &Machine| {
            let a = (m.ram.ri16(p) as i32 as u32) << 4;
            let b = (m.ram.ri16(p.wrapping_add(2)) as i32 as u32) << 2;
            s4.wrapping_add(0x10).wrapping_add(b.wrapping_add(a))
        };
        match sub {
            0 => {
                let d = v(w(self, 0));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(0x18));
                self.w3a_copy(d, p.wrapping_add(8));
            }
            1 => {
                let s0 = w(self, 0);
                self.ram.w32(s4 + 0xd0, p.wrapping_add(0x18));
                self.w3a_copy(sp, p.wrapping_add(8));
                let d = v(s0);
                for k in 0..4 {
                    let r = self.f_1ebc38() as i32 as f32;
                    let lo = self.ram.rf32(sp);
                    let f = (self.ram.rf32(sp + 4) - lo) * r * RAND_SCALE + lo;
                    self.ram.wf32(d.wrapping_add(4 * k), f);
                }
            }
            2 => {
                let r = vscale(self.w3a_lq(v(w(self, 4))), -1.0);
                self.w3a_sq(v(w(self, 0)), r);
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
            }
            3 => {
                self.w3a_copy((w(self, 0) << 4).wrapping_add(0x001f_4070), v(w(self, 4)));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
            }
            4 => {
                self.w3a_copy(v(w(self, 4)), (w(self, 0) << 4).wrapping_add(0x001f_4070));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
            }
            5 => {
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
                let m = self.ram.r32(Self::w3a_areg(s4, w(self, 4)));
                self.w3a_copy(v(w(self, 0)), m.wrapping_add(0x30));
            }
            6 => {
                let (a1, a3, b) = (w(self, 0), h(self, 4), h(self, 6));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
                let m1 = self.ram.r32(Self::w3a_areg(s4, a3));
                let m2 = self.ram.r32(Self::w3a_areg(s4, b));
                let r = vadd(self.w3a_lq(m1.wrapping_add(0x30)), self.w3a_lq(m2.wrapping_add(0x30)));
                self.w3a_sq(v(a1), r);
                let m1 = self.ram.r32(Self::w3a_areg(s4, a3));
                let r = vscale(self.w3a_lq(m1.wrapping_add(0x30)), ps2_div(1.0, 2.0));
                self.w3a_sq(v(a1), r);
            }
            7..=9 => {
                let (a1, a, b) = (w(self, 0), h(self, 4), h(self, 6));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
                let (x, y) = (self.w3a_lq(v(a)), self.w3a_lq(v(b)));
                let r = match sub {
                    7 => vadd(x, y),
                    8 => vsub(x, y),
                    _ => [x[0] * y[0], x[1] * y[1], x[2] * y[2], x[3] * y[3]],
                };
                self.w3a_sq(v(a1), r);
            }
            10 => {
                let (a, b, f) = (h(self, 0), h(self, 2), self.ram.rf32(p.wrapping_add(4)));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
                let r = vscale(self.w3a_lq(v(b)), ps2_div(1.0, f));
                self.w3a_sq(v(a), r);
            }
            11 => {
                let (a, b) = (w(self, 0), w(self, 4));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
                let r = vnorm(self.w3a_lq(v(b)));
                self.w3a_sq(v(a), r);
            }
            12 | 13 => {
                let (a, b, k) = (h(self, 0), h(self, 2), w(self, 4));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
                let f = self.ram.rf32(Self::w3a_freg(s4, k));
                let x = self.w3a_lq(v(b));
                let r = if sub == 12 { vscale(x, f) } else { vscale3(x, f) };
                self.w3a_sq(v(a), r);
            }
            14..=16 => {
                let c = comp(self);
                let f = match sub {
                    14 => self.ram.rf32(p.wrapping_add(4)),
                    15 => self.ram.rf32(c) * self.ram.rf32(p.wrapping_add(4)),
                    _ => self.ram.rf32(c) * self.ram.rf32(Self::w3a_freg(s4, w(self, 4))),
                };
                self.ram.wf32(c, f);
                let d = self.ram.r32(s4 + 0xd0).wrapping_add(8);
                self.ram.w32(s4 + 0xd0, d);
            }
            17 | 18 => {
                let a1 = h(self, 0);
                let a = self.ram.ri8(p.wrapping_add(2)) as i32 as u32;
                let b = self.ram.ri8(p.wrapping_add(3)) as i32 as u32;
                let t = self.ram.rf32(p.wrapping_add(4));
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
                let (x, y) = (self.w3a_lq(v(a)), self.w3a_lq(v(b)));
                // VADDw.x (1), VSUB.x (1 - t), VMULAx (x t), VMADDx (+ y (1 - t)); 18 keeps x's w (VMOVE.w)
                let u = 1.0 - t;
                let mut r: [f32; 4] = std::array::from_fn(|c| x[c] * t + y[c] * u);
                if sub == 18 {
                    r[3] = x[3];
                }
                self.w3a_sq(v(a1), r);
            }
            19 | 20 => {
                let s0 = w(self, 0);
                let (f, k) = if sub == 19 { (self.ram.r32(s4 + 0xa4), w(self, 4)) } else { (self.ram.r32(Self::w3a_areg(s4, h(self, 4))), h(self, 6)) };
                self.ram.w32(s4 + 0xd0, p.wrapping_add(8));
                let bone = self.ram.r32(Self::w3a_ireg(s4, k));
                let m = self.f_19068c(self.ram.r32(f.wrapping_add(0x114)), self.ram.r32(f.wrapping_add(0x110)), bone);
                self.w3a_copy(v(s0), m.wrapping_add(0x30));
            }
            21 | 22 => {
                let s1 = w(self, 0);
                let (a2, s0, s2) = if sub == 21 {
                    (w(self, 4), w(self, 8), w(self, 0xc))
                } else {
                    let r = |m: &Machine, off: u32| m.ram.r32(Self::w3a_ireg(s4, w(m, off)));
                    (r(self, 4), r(self, 8), r(self, 0xc))
                };
                self.ram.w32(s4 + 0xd0, p.wrapping_add(0x18));
                let f = self.ram.r32(s4 + 0xa4);
                let s3 = self.f_19068c(self.ram.r32(f.wrapping_add(0x114)), self.ram.r32(f.wrapping_add(0x110)), a2);
                let ang = |x: u32| (x as i32 as f32) * 180.0 * (1.0 / 2048.0) - 360.0;
                let a = if sub == 21 { sp + 0x10 } else { sp + 0x20 };
                self.ram.wf32(a, ang(s0));
                self.ram.wf32(a + 4, ang(s2));
                self.ram.w32(a + 8, 0);
                self.ram.wf32(a + 0xc, 1.0);
                self.f_121b64(a, a);
                let r0 = self.w3a_lq(s3);
                let r1 = self.w3a_lq(s3.wrapping_add(0x10));
                let r2 = self.w3a_lq(s3.wrapping_add(0x20));
                let x = self.w3a_lq(a);
                let o: [f32; 4] = std::array::from_fn(|c| (r0[c] * x[0] + r1[c] * x[1]) + r2[c] * x[2]);
                self.w3a_sq(v(s1), o);
            }
            23 => {
                let r = vnorm(self.w3a_lq(CAMERA_DIR));
                self.w3a_sq(v(w(self, 0)), r);
                let d = self.ram.r32(s4 + 0xd0).wrapping_add(8);
                self.ram.w32(s4 + 0xd0, d);
            }
            _ => {}
        }
    }

    /// 0x1939c0: effect command 3: 0 an integer register (+0x50) set inline, 1 a float register (+0x60) the angle
    /// of an integer register (0x10000 a turn, made degrees). 0.
    pub(crate) fn f_1939c0(&mut self, a0: u32) -> u32 {
        let p0 = self.ram.r32(a0 + 0xd0);
        let sub = self.ram.r32(p0);
        let p = p0.wrapping_add(4);
        self.ram.w32(a0 + 0xd0, p);
        match sub {
            0 => {
                self.ram.w32(Self::w3a_ireg(a0, self.ram.r32(p)), self.ram.r32(p.wrapping_add(4)));
            }
            1 => {
                let i = self.ram.ri32(Self::w3a_ireg(a0, self.ram.r32(p.wrapping_add(4))));
                self.ram.wf32(Self::w3a_freg(a0, self.ram.r32(p)), i as f32 * f32::from_bits(0x3bb4_0000));
            }
            _ => return 0,
        }
        let d = self.ram.r32(a0 + 0xd0).wrapping_add(8);
        self.ram.w32(a0 + 0xd0, d);
        0
    }

    /// 0x193a54: effect command 4, the float registers (+0x60): 0..3 a register and an inline float added /
    /// subtracted / multiplied / divided, 4 set inline, 5 random between two inline floats, 6..9 two registers
    /// added / subtracted / multiplied / divided. 0.
    pub(crate) fn f_193a54(&mut self, a0: u32) -> u32 {
        let s0 = a0;
        let p0 = self.ram.r32(s0 + 0xd0);
        let sub = self.ram.r32(p0);
        let p = p0.wrapping_add(4);
        self.ram.w32(s0 + 0xd0, p);
        let op = |k: u32, a: f32, b: f32| match k {
            0 => a + b,
            1 => a - b,
            2 => a * b,
            _ => ps2_div(a, b),
        };
        let hreg = |m: &Machine, off: u32| Self::w3a_freg(s0, m.ram.ri16(p.wrapping_add(off)) as i32 as u32);
        let mut step = 8;
        match sub {
            0..=3 => {
                let d = hreg(self, 0);
                let f = op(sub, self.ram.rf32(hreg(self, 2)), self.ram.rf32(p.wrapping_add(4)));
                self.ram.wf32(d, f);
            }
            4 => {
                self.ram.wf32(Self::w3a_freg(s0, self.ram.r32(p)), self.ram.rf32(p.wrapping_add(4)));
            }
            5 => {
                let r = self.f_1ebc38() as i32 as f32;
                let v1 = self.ram.r32(s0 + 0xd0);
                let lo = self.ram.rf32(v1.wrapping_add(8));
                let f = (self.ram.rf32(v1.wrapping_add(0xc)) - lo) * r * RAND_SCALE + lo;
                self.ram.wf32(Self::w3a_freg(s0, self.ram.r32(v1)), f);
                step = 0x18;
            }
            6..=9 => {
                let d = Self::w3a_freg(s0, self.ram.r32(p));
                let f = op(sub - 6, self.ram.rf32(hreg(self, 4)), self.ram.rf32(hreg(self, 6)));
                self.ram.wf32(d, f);
            }
            _ => return 0,
        }
        let d = self.ram.r32(s0 + 0xd0).wrapping_add(step);
        self.ram.w32(s0 + 0xd0, d);
        0
    }

    /// 0x193cec: effect command 5, memory through the pointer registers (+0x70): 0 a register set to an inline
    /// relative address, 1..8 a word at a register + offset set / added / subtracted / multiplied / divided / or-ed /
    /// and-ed / cleared by an inline value, 9 / 10 an integer / float register plus such a word / float, 11 a vector
    /// register loaded from one, 12 / 13 / 14 the result +0xa8 an inline mask / an integer register and such a word
    /// (13 / 14 at the owner +0xa4), 15 a byte / half / word / float / quad copied within the object. 0.
    pub(crate) fn f_193cec(&mut self, a0: u32) -> u32 {
        let a2 = a0;
        let p0 = self.ram.r32(a2 + 0xd0);
        let sub = self.ram.r32(p0);
        let p = p0.wrapping_add(4);
        self.ram.w32(a2 + 0xd0, p);
        let at = |m: &Machine, ko: u32, oo: u32| {
            let k = m.ram.ri16(p.wrapping_add(ko)) as i32 as u32;
            let o = m.ram.ri16(p.wrapping_add(oo)) as i32 as u32;
            m.ram.r32(Self::w3a_areg(a2, k)).wrapping_add(o)
        };
        let w = |m: &Machine, off: u32| m.ram.r32(p.wrapping_add(off));
        match sub {
            0 => {
                self.ram.w32(Self::w3a_areg(a2, w(self, 4)), w(self, 0).wrapping_add(p));
            }
            1..=8 => {
                let a = at(self, 0, 2);
                let x = w(self, 4);
                let old = self.ram.r32(a);
                let v = match sub {
                    1 => x,
                    2 => old.wrapping_add(x),
                    3 => old.wrapping_sub(x),
                    4 => old.wrapping_mul(x),
                    5 => {
                        if x == 0 {
                            0
                        } else {
                            (old as i32).wrapping_div(x as i32) as u32
                        }
                    }
                    6 => old | x,
                    7 => old & x,
                    _ => !x & old,
                };
                self.ram.w32(a, v);
            }
            9 => {
                let d = Self::w3a_ireg(a2, w(self, 0));
                let a = at(self, 4, 6);
                let v = self.ram.r32(d).wrapping_add(self.ram.r32(a));
                self.ram.w32(d, v);
            }
            10 => {
                let d = Self::w3a_freg(a2, w(self, 0));
                let a = at(self, 4, 6);
                let f = self.ram.rf32(d) + self.ram.rf32(a);
                self.ram.wf32(d, f);
            }
            11 => {
                let d = Self::w3a_vreg(a2, w(self, 0));
                let a = at(self, 4, 6);
                self.w3a_copy(d, a);
                self.ram.w32(a2 + 0xd0, p.wrapping_add(8));
                return 0;
            }
            12..=14 => {
                self.ram.w32(a2 + 0xa8, 0);
                let v = match sub {
                    12 => w(self, 0) & self.ram.r32(at(self, 4, 6)),
                    13 => w(self, 0) & self.ram.r32(self.ram.r32(a2 + 0xa4).wrapping_add(w(self, 4))),
                    _ => self.ram.r32(Self::w3a_ireg(a2, w(self, 0))) & self.ram.r32(self.ram.r32(a2 + 0xa4).wrapping_add(w(self, 4))),
                };
                self.ram.w32(a2 + 0xa8, v);
                self.ram.w32(a2 + 0xd0, p.wrapping_add(8));
                return 0;
            }
            15 => {
                let d = a2.wrapping_add(self.ram.ri16(p) as i32 as u32);
                let s = a2.wrapping_add(self.ram.ri16(p.wrapping_add(2)) as i32 as u32);
                match w(self, 4) {
                    0 => self.ram.w8(d, self.ram.r8(s)),
                    1 => self.ram.w16(d, self.ram.r16(s)),
                    2 => self.ram.w32(d, self.ram.r32(s)),
                    3 => self.ram.wf32(d, self.ram.rf32(s)),
                    4 => self.w3a_copy(d, s),
                    _ => {}
                }
            }
            _ => return 0,
        }
        let d = self.ram.r32(a2 + 0xd0).wrapping_add(8);
        self.ram.w32(a2 + 0xd0, d);
        0
    }

    /// 0x1940d0: effect command 6, the drawing state: 0 the alpha blend (0x11176c), 1 / 2 the blend's fix value
    /// (0x111af0: from a model's part colour, or inline), 3 the alpha test (0x111e68), 4 / 5 the GS context 1 / 2
    /// (0x1f4320 bit 8, PRIM bit 0x200), 6 the packet's flush, 7 / 8 the light colour (0x1d7ae0 on 0x1f47a0) from a
    /// model's part colour / 255 (8 also applied, 0x10792c), 9 / 12 the light colour from an inline RGB (12 also
    /// applied), 10 the Z write mask (0x112f24), 11 the lights applied. 0.
    pub(crate) fn f_1940d0(&mut self, a0: u32) -> u32 {
        let s1 = a0;
        let p0 = self.ram.r32(s1 + 0xd0);
        let sub = self.ram.r32(p0);
        let p = p0.wrapping_add(4);
        self.ram.w32(s1 + 0xd0, p);
        const LIGHTS: u32 = 0x001f_47a0;
        const PRIM_BITS: u32 = 0x001f_4e10;
        let sext = |v: u32| v as i32 as i64 as u64;
        let h = |m: &Machine, off: u32| m.ram.ri16(p.wrapping_add(off)) as i32;
        let w = |m: &Machine, off: u32| m.ram.r32(p.wrapping_add(off));
        match sub {
            0 => self.f_11176c(sext(w(self, 0)), w(self, 4)),
            1 => {
                let e = (h(self, 4) as u32).wrapping_mul(0x18).wrapping_add(self.ram.r32(s1 + 0xe0));
                let c = ((h(self, 6) as u32) << 4).wrapping_add(self.ram.r32(e.wrapping_add(0x10)));
                let a2 = self.ram.rf32(c.wrapping_add(0xc)) as i32;
                self.f_111af0(h(self, 0) as i64 as u64, h(self, 2) as u32, a2 as i64 as u64);
            }
            2 => self.f_111af0(h(self, 0) as i64 as u64, h(self, 2) as u32, sext(w(self, 4))),
            3 => {
                let b = |m: &Machine, off: u32| m.ram.r8(p.wrapping_add(off)) as u32;
                self.f_111e68(w(self, 0), b(self, 4), b(self, 5), b(self, 6));
            }
            4 => {
                let v = self.ram.r32(0x001f_4320) & 0xffff_fff7;
                self.ram.w32(0x001f_4320, v);
                let b = self.ram.r64(PRIM_BITS) | 0x200;
                self.ram.w64(PRIM_BITS, b);
            }
            5 => {
                let v = self.ram.r32(0x001f_4320) | 8;
                self.ram.w32(0x001f_4320, v);
                let b = self.ram.r64(PRIM_BITS) & !0x200;
                self.ram.w64(PRIM_BITS, b);
            }
            6 => self.f_11c2d8(),
            7 | 8 => {
                let sp = frame_enter(&mut self.ram, 0x40);
                let s0 = w(self, 0);
                let e0 = self.ram.r32(s1 + 0xe0);
                let k = self.f_16e40c(self.ram.r32(e0.wrapping_add(8)), w(self, 4));
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(8);
                self.ram.w32(s1 + 0xd0, d);
                let e = s0.wrapping_mul(0x18).wrapping_add(self.ram.r32(s1 + 0xe0));
                let c = (k << 4).wrapping_add(self.ram.r32(e.wrapping_add(0x10)));
                let (z, col) = if sub == 7 { (sp, sp + 0x10) } else { (sp + 0x20, sp + 0x30) };
                let v = vscale(self.w3a_lq(c), ps2_div(1.0, 255.0));
                self.w3a_sq(col, v);
                self.w3a_sq(z, [0.0; 4]);
                self.f_1d7ae0(LIGHTS, z, z, z, col);
                if sub == 8 {
                    self.f_10792c(LIGHTS);
                }
                frame_leave(&mut self.ram, sp, 0x40);
                return 0;
            }
            9 | 12 => {
                let sp = frame_enter(&mut self.ram, 0x20);
                let v1 = w(self, 0);
                self.ram.w32(s1 + 0xd0, p.wrapping_add(8));
                let ch = |s: u32| (((v1 as i32) >> s) & 0xff) as f32 / 255.0;
                self.ram.wf32(sp + 0x10, ch(0));
                self.ram.wf32(sp + 0x14, ch(8));
                self.ram.wf32(sp + 0x18, ch(16));
                self.ram.w32(sp + 0x1c, 0);
                self.w3a_sq(sp, [0.0; 4]);
                self.f_1d7ae0(LIGHTS, sp, sp, sp, sp + 0x10);
                if sub == 12 {
                    self.f_10792c(LIGHTS);
                }
                frame_leave(&mut self.ram, sp, 0x20);
                return 0;
            }
            10 => self.f_112f24(sext(w(self, 0))),
            11 => self.f_10792c(LIGHTS),
            _ => return 0,
        }
        let d = self.ram.r32(s1 + 0xd0).wrapping_add(8);
        self.ram.w32(s1 + 0xd0, d);
        0
    }
}

// ---- the effect command 7 (0x1944e0): the effect's model nodes

impl Machine {
    /// The model node entries 0x1944e0 works on: all of them (+0xdc) when the index is negative, else the one.
    fn w3a_range(&self, s1: u32, idx: i32) -> std::ops::Range<i32> {
        if idx < 0 {
            0..self.ram.ri32(s1 + 0xdc)
        } else {
            idx..idx.wrapping_add(1)
        }
    }

    /// The model node entry `i` (+0xe0, 0x18 bytes each: +0 its "hidden" word, +8 the node, +0x10 / +0x14 its
    /// matrices).
    fn w3a_entry(&self, s1: u32, i: i32) -> u32 {
        self.ram.r32(s1 + 0xe0).wrapping_add((i as u32).wrapping_mul(0x18))
    }

    /// The model node of the entry `i`.
    fn w3a_node(&self, s1: u32, i: i32) -> u32 {
        let e = self.w3a_entry(s1, i);
        self.ram.r32(e.wrapping_add(8))
    }

    /// 64 bytes copied (four lq / sq).
    fn w3a_copy64(&mut self, dst: u32, src: u32) {
        for k in 0..4 {
            self.w3a_copy(dst.wrapping_add(0x10 * k), src.wrapping_add(0x10 * k));
        }
    }

    /// The xyz of the quad word `src` into `dst` (three lwc1 / swc1).
    fn w3a_copy3(&mut self, dst: u32, src: u32) {
        for k in 0..3 {
            let f = self.ram.rf32(src.wrapping_add(4 * k));
            self.ram.wf32(dst.wrapping_add(4 * k), f);
        }
    }

    /// The matrix at `src` with its row 3 made (0, 0, 0, 1) and transposed (pextlw / pextuw / pcpyld / pcpyud) at
    /// `dst`.
    fn w3a_transposed(&mut self, dst: u32, src: u32) {
        self.w3a_copy64(dst, src);
        self.w3a_sq(dst + 0x30, [0.0, 0.0, 0.0, 1.0]);
        let r: [[u32; 4]; 4] = std::array::from_fn(|i| std::array::from_fn(|j| self.ram.r32(dst + 0x10 * i as u32 + 4 * j as u32)));
        for (i, row) in r.iter().enumerate() {
            for (j, w) in row.iter().enumerate() {
                self.ram.w32(dst + 0x10 * j as u32 + 4 * i as u32, *w);
            }
        }
    }

    /// 0x1944e0: effect command 7, the effect's model nodes (+0xe0; one by index or all of them when it is negative)
    /// by its sub-command: 0..3 / 23 / 24 / 37 / 38 placed (0x170454) at an inline point, a vector register, a
    /// matrix's position, the middle of two, a fighter's bone, a point through a matrix (37 the node's position
    /// read back, 0x170540); 4 / 5 their scale from the owner's +0x15c (5 also placed); 6 / 7 / 25 / 26 / 36 moved
    /// (inline, a vector register, a random direction, a random component, along a part's axis); 8..11 drawn
    /// (0x16eb68 / 0x170688, with the packet's flush); 12 drawn with the camera (0x105900); 13 / 14 / 15 their
    /// texture animation (0x1059f4 / 0x105a70; 15 with the blend fix from a part's colour (0x111af0) or the
    /// particles as billboards (0x118688)); 16 / 17 their texture scroll (0x10743c / 0x107510); 18..21 / 35 a part's
    /// matrices set / moved / randomised; 22 hidden word set; 27..34 / 39 their rotation (+0x30 / +0x70) copied from
    /// a matrix, the camera (0x1f4550, transposed) or the identity; 40 a pointer register a node's part matrix. 0.
    pub(crate) fn f_1944e0(&mut self, a0: u32) -> u32 {
        let sp = frame_enter(&mut self.ram, 0x1c0);
        self.w3a_model_cmd(a0, sp);
        frame_leave(&mut self.ram, sp, 0x1c0);
        0
    }

    /// The body of 0x1944e0, `sp` its stack buffers.
    fn w3a_model_cmd(&mut self, s1: u32, sp: u32) {
        let p0 = self.ram.r32(s1 + 0xd0);
        let sub = self.ram.r32(p0);
        let p = p0.wrapping_add(4);
        self.ram.w32(s1 + 0xd0, p);
        let w = |m: &Machine, off: u32| m.ram.r32(p.wrapping_add(off));
        let iw = |m: &Machine, off: u32| m.ram.ri32(p.wrapping_add(off));
        let h = |m: &Machine, off: u32| m.ram.ri16(p.wrapping_add(off)) as i32;
        let set_d0 = |m: &mut Machine, v: u32| m.ram.w32(s1 + 0xd0, v);
        let rand_f = |m: &mut Machine, lo_at: u32| {
            let r = m.f_1ebc38() as i32 as f32;
            let lo = m.ram.rf32(lo_at);
            (m.ram.rf32(lo_at.wrapping_add(4)) - lo) * r * RAND_SCALE + lo
        };
        match sub {
            0 => {
                let idx = iw(self, 0);
                set_d0(self, p.wrapping_add(8));
                for i in self.w3a_range(s1, idx) {
                    let at = self.ram.r32(s1 + 0xd0);
                    self.f_170454(self.w3a_node(s1, i), at);
                }
                set_d0(self, p.wrapping_add(0x18));
            }
            1 | 2 => {
                let idx = iw(self, 0);
                let k = w(self, 4);
                set_d0(self, p.wrapping_add(8));
                for i in self.w3a_range(s1, idx) {
                    let at = if sub == 1 { Self::w3a_vreg(s1, k) } else { self.ram.r32(Self::w3a_areg(s1, k)).wrapping_add(0x30) };
                    self.f_170454(self.w3a_node(s1, i), at);
                }
            }
            3 => {
                let idx = iw(self, 0);
                let (a, b) = (h(self, 4) as u32, h(self, 6) as u32);
                set_d0(self, p.wrapping_add(8));
                self.w3a_copy(sp, self.ram.r32(Self::w3a_areg(s1, a)).wrapping_add(0x30));
                let m2 = self.ram.r32(Self::w3a_areg(s1, b)).wrapping_add(0x30);
                let v = vadd(self.w3a_lq(sp), self.w3a_lq(m2));
                self.w3a_sq(sp, v);
                let v = vscale(self.w3a_lq(sp), ps2_div(1.0, 2.0));
                self.w3a_sq(sp, v);
                for i in self.w3a_range(s1, idx) {
                    self.f_170454(self.w3a_node(s1, i), sp);
                }
            }
            4 | 5 => {
                let idx = iw(self, 0);
                let k = w(self, 4);
                set_d0(self, p.wrapping_add(8));
                for i in self.w3a_range(s1, idx) {
                    if sub == 5 {
                        let at = self.ram.r32(Self::w3a_areg(s1, k)).wrapping_add(0x30);
                        self.f_170454(self.w3a_node(s1, i), at);
                    }
                    let n = self.w3a_node(s1, i);
                    let f = self.ram.rf32(self.ram.r32(s1 + 0xa4).wrapping_add(0x15c));
                    self.ram.wf32(n.wrapping_add(0xa4), f);
                }
            }
            6 => {
                let idx = iw(self, 0);
                set_d0(self, p.wrapping_add(8));
                let d = p.wrapping_add(8);
                for i in self.w3a_range(s1, idx) {
                    let n = self.w3a_node(s1, i).wrapping_add(0xa0);
                    let v = vadd(self.w3a_lq(n), self.w3a_lq(d));
                    self.w3a_sq(n, v);
                }
                set_d0(self, p.wrapping_add(0x18));
            }
            7 => {
                let idx = iw(self, 0);
                let k = w(self, 4);
                set_d0(self, p.wrapping_add(8));
                self.w3a_copy(sp + 0x10, Self::w3a_vreg(s1, k));
                self.ram.w32(sp + 0x1c, 0);
                for i in self.w3a_range(s1, idx) {
                    let n = self.w3a_node(s1, i).wrapping_add(0xa0);
                    let v = vadd(self.w3a_lq(n), self.w3a_lq(sp + 0x10));
                    self.w3a_sq(n, v);
                }
            }
            8..=10 => {
                let idx = iw(self, 0);
                set_d0(self, p.wrapping_add(8));
                for i in self.w3a_range(s1, idx) {
                    if self.ram.r32(self.w3a_entry(s1, i)) != 0 {
                        continue;
                    }
                    if sub != 9 {
                        self.f_16eb68(self.w3a_node(s1, i));
                    }
                    if sub != 8 {
                        self.f_170688(self.w3a_node(s1, i));
                    }
                }
            }
            11 => {
                let idx = iw(self, 0);
                set_d0(self, p.wrapping_add(8));
                if idx < 0 {
                    for i in self.w3a_range(s1, idx) {
                        if self.ram.r32(self.w3a_entry(s1, i)) == 0 {
                            self.f_16eb68(self.w3a_node(s1, i));
                        }
                    }
                    self.f_11c2d8();
                    for i in self.w3a_range(s1, idx) {
                        if self.ram.r32(self.w3a_entry(s1, i)) == 0 {
                            self.f_170688(self.w3a_node(s1, i));
                        }
                    }
                } else if self.ram.r32(self.w3a_entry(s1, idx)) == 0 {
                    self.f_16eb68(self.w3a_node(s1, idx));
                    self.f_11c2d8();
                    self.f_170688(self.w3a_node(s1, idx));
                }
            }
            12 => {
                let i = iw(self, 0);
                set_d0(self, p.wrapping_add(8));
                let n = self.w3a_node(s1, i);
                self.f_105900(self.ram.r32(n.wrapping_add(0x10)), 0x001f_4760, VIEW_PROJECTION);
            }
            13 | 14 => {
                let idx = iw(self, 0);
                let s2 = if sub == 13 {
                    let first = self.w3a_node(s1, 0);
                    self.f_16e44c(first, w(self, 4))
                } else {
                    w(self, 4)
                };
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(8);
                set_d0(self, d);
                for i in self.w3a_range(s1, idx) {
                    if self.ram.r32(self.w3a_entry(s1, i)) != 0 {
                        continue;
                    }
                    let o = self.ram.r32(self.w3a_node(s1, i).wrapping_add(0x10));
                    if sub == 13 {
                        self.f_1059f4(o, s2);
                    } else {
                        self.f_105a70(o, s2);
                    }
                }
            }
            15 => self.w3a_model_anim(s1, p, sp),
            16 | 17 => {
                let idx = iw(self, 0);
                let first = self.w3a_node(s1, 0);
                let a1 = self.f_16e44c(first, w(self, 4));
                let d = self.ram.r32(s1 + 0xd0);
                set_d0(self, d.wrapping_add(8));
                let buf = if sub == 16 { sp + 0x20 } else { sp + 0x30 };
                self.w3a_copy(buf, d.wrapping_add(8));
                set_d0(self, d.wrapping_add(0x18));
                for i in self.w3a_range(s1, idx) {
                    let o = self.ram.r32(self.w3a_node(s1, i).wrapping_add(0x10));
                    let t = self.ram.r32(self.ram.r32(o.wrapping_add(0x1c)).wrapping_add(8)).wrapping_add(a1 << 7);
                    if sub == 16 {
                        self.f_10743c(t, buf);
                    } else {
                        self.f_107510(t, buf);
                    }
                }
            }
            18..=20 => {
                let idx = iw(self, 0);
                let first = self.w3a_node(s1, 0);
                let k = self.f_16e40c(first, w(self, 4));
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(8);
                set_d0(self, d);
                let off = if sub == 18 { 0x10 } else { 0x14 };
                for i in self.w3a_range(s1, idx) {
                    let m = (k << 4).wrapping_add(self.ram.r32(self.w3a_entry(s1, i).wrapping_add(off)));
                    if sub == 20 {
                        let v = vadd(self.w3a_lq(m), self.w3a_lq(d));
                        self.w3a_sq(m, v);
                    } else {
                        self.w3a_copy(m, d);
                    }
                }
                set_d0(self, d.wrapping_add(0x10));
            }
            21 => {
                let idx = iw(self, 0);
                let first = self.w3a_node(s1, 0);
                let s2 = self.f_16e40c(first, w(self, 4));
                for i in self.w3a_range(s1, idx) {
                    let d = self.ram.r32(s1 + 0xd0);
                    let x = rand_f(self, d.wrapping_add(8));
                    self.ram.wf32(sp + 0x40, x);
                    let d = self.ram.r32(s1 + 0xd0);
                    let y = rand_f(self, d.wrapping_add(0x10));
                    self.ram.wf32(sp + 0x44, y);
                    let d = self.ram.r32(s1 + 0xd0);
                    let z = rand_f(self, d.wrapping_add(0x18));
                    self.ram.wf32(sp + 0x48, z);
                    self.ram.wf32(sp + 0x4c, 1.0);
                    let m = (s2 << 4).wrapping_add(self.ram.r32(self.w3a_entry(s1, i).wrapping_add(0x14)));
                    self.w3a_copy(m, sp + 0x40);
                }
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(0x28);
                set_d0(self, d);
            }
            22 => {
                let idx = iw(self, 0);
                let v = w(self, 4);
                set_d0(self, p.wrapping_add(8));
                for i in self.w3a_range(s1, idx) {
                    let e = self.w3a_entry(s1, i);
                    self.ram.w32(e, v);
                }
            }
            23 | 24 => {
                let idx = iw(self, 0);
                let k = w(self, 4);
                set_d0(self, p.wrapping_add(8));
                let f = self.ram.r32(s1 + 0xa4);
                let bone = if sub == 23 { k } else { self.ram.r32(Self::w3a_ireg(s1, k)) };
                let s2 = self.f_19068c(self.ram.r32(f.wrapping_add(0x114)), self.ram.r32(f.wrapping_add(0x110)), bone);
                for i in self.w3a_range(s1, idx) {
                    self.f_170454(self.w3a_node(s1, i), s2.wrapping_add(0x30));
                }
            }
            25 => {
                let idx = iw(self, 0);
                let mask = w(self, 4);
                let (lo, hi) = (self.ram.rf32(p.wrapping_add(8)), self.ram.rf32(p.wrapping_add(0xc)));
                set_d0(self, p.wrapping_add(0x18));
                let b = sp + 0x50;
                for i in self.w3a_range(s1, idx) {
                    self.w3a_sq(b, [0.0; 4]);
                    for (bit, off) in [(1, 0), (2, 4), (4, 8)] {
                        if mask & bit != 0 {
                            let f = self.w3a_rand_f(512.0, -256.0);
                            self.ram.wf32(b + off, f);
                        }
                    }
                    let v = vnorm(self.w3a_lq(b));
                    self.w3a_sq(b, v);
                    let r = self.f_1ebc38() as i32 as f32;
                    let f = lo + (hi - lo) * r * RAND_SCALE;
                    let v = vscale(self.w3a_lq(b), f);
                    self.w3a_sq(b, v);
                    let n = self.w3a_node(s1, i).wrapping_add(0xa0);
                    let v = vadd(self.w3a_lq(n), self.w3a_lq(b));
                    self.w3a_sq(n, v);
                }
            }
            26 => {
                let idx = iw(self, 0);
                let c = w(self, 4);
                set_d0(self, p.wrapping_add(8));
                for i in self.w3a_range(s1, idx) {
                    let r = self.f_1ebc38() as i32 as f32;
                    let a = self.w3a_node(s1, i).wrapping_add(0xa0).wrapping_add(c << 2);
                    let d = self.ram.r32(s1 + 0xd0);
                    let lo = self.ram.rf32(d);
                    let f = (self.ram.rf32(d.wrapping_add(4)) - lo) * r * RAND_SCALE + lo;
                    let v = f + self.ram.rf32(a);
                    self.ram.wf32(a, v);
                }
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(0x10);
                set_d0(self, d);
            }
            27..=30 => {
                let idx = iw(self, 0);
                let k = w(self, 4);
                set_d0(self, p.wrapping_add(8));
                let base = if sub <= 28 { 0x30 } else { 0x70 };
                for i in self.w3a_range(s1, idx) {
                    let m = self.ram.r32(Self::w3a_areg(s1, k));
                    let n = self.w3a_node(s1, i).wrapping_add(base);
                    if sub == 27 || sub == 29 {
                        self.w3a_copy64(n, m);
                    } else {
                        for r in 0..3 {
                            let m = self.ram.r32(Self::w3a_areg(s1, k));
                            let n = self.w3a_node(s1, i).wrapping_add(base + 0x10 * r);
                            self.w3a_copy3(n, m.wrapping_add(0x10 * r));
                        }
                    }
                }
            }
            31 | 34 => {
                let (idx, a2, s2, s3, buf) = if sub == 31 {
                    let a = self.ram.ri8(p.wrapping_add(1)) as i32 as u32;
                    let m = self.ram.r32(Self::w3a_areg(s1, a));
                    set_d0(self, p.wrapping_add(8));
                    self.w3a_transposed(sp + 0x60, m);
                    (self.ram.ri8(p) as i32, h(self, 2), h(self, 4), h(self, 6), sp + 0x60)
                } else {
                    set_d0(self, p.wrapping_add(8));
                    self.w3a_transposed(sp + 0x120, 0x001f_4550);
                    (h(self, 0), h(self, 2), h(self, 4), h(self, 6), sp + 0x120)
                };
                for i in self.w3a_range(s1, idx) {
                    for (r, row) in [a2, s2, s3].into_iter().enumerate() {
                        let n = self.w3a_node(s1, i).wrapping_add(0x70 + 0x10 * r as u32);
                        self.w3a_copy3(n, ((row as u32) << 4).wrapping_add(buf));
                    }
                }
            }
            32 | 33 => {
                let idx = iw(self, 0);
                set_d0(self, p.wrapping_add(8));
                let buf = if sub == 32 { sp + 0xa0 } else { sp + 0xe0 };
                self.w3a_transposed(buf, 0x001f_4550);
                for i in self.w3a_range(s1, idx) {
                    let n = self.w3a_node(s1, i).wrapping_add(0x70);
                    if sub == 32 {
                        self.w3a_copy64(n, buf);
                    } else {
                        for r in 0..3 {
                            let n = self.w3a_node(s1, i).wrapping_add(0x70 + 0x10 * r);
                            self.w3a_copy3(n, buf + 0x10 * r);
                        }
                    }
                }
            }
            35 => {
                let idx = iw(self, 0);
                let s2 = h(self, 6) as u32;
                let first = self.w3a_node(s1, 0);
                let k = self.f_16e40c(first, h(self, 4) as u32);
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(8);
                set_d0(self, d);
                for i in self.w3a_range(s1, idx) {
                    let m = (k << 4).wrapping_add(self.ram.r32(self.w3a_entry(s1, i).wrapping_add(0x10)));
                    self.w3a_copy(m, Self::w3a_vreg(s1, s2));
                }
            }
            36 => {
                let idx = h(self, 0);
                let f = self.ram.rf32(p.wrapping_add(4));
                let first = self.w3a_node(s1, 0);
                let k = self.f_16e40c(first, h(self, 2) as u32);
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(8);
                set_d0(self, d);
                for i in self.w3a_range(s1, idx) {
                    let n = self.w3a_node(s1, i);
                    let axis = k.wrapping_mul(0xb0).wrapping_add(self.ram.r32(n.wrapping_add(0x14))).wrapping_add(0x70);
                    let v = vscale(self.w3a_lq(axis), f);
                    self.w3a_sq(sp + 0x50, v);
                    self.ram.w32(sp + 0x5c, 0);
                    let n = self.w3a_node(s1, i).wrapping_add(0xa0);
                    let v = vadd(self.w3a_lq(n), self.w3a_lq(sp + 0x50));
                    self.w3a_sq(n, v);
                }
            }
            37 => {
                let n = self.w3a_node(s1, iw(self, 0));
                self.f_170540(n, Self::w3a_vreg(s1, w(self, 4)));
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(8);
                set_d0(self, d);
            }
            38 => {
                let idx = iw(self, 0);
                let k = w(self, 4);
                set_d0(self, p.wrapping_add(8));
                let m = sp + 0x170;
                self.w3a_copy64(m, self.ram.r32(Self::w3a_areg(s1, k)));
                self.w3a_copy(sp + 0x160, sp + 0x1a0);
                for r in 0..3 {
                    let v = vnorm(self.w3a_lq(m + 0x10 * r));
                    self.w3a_sq(m + 0x10 * r, v);
                }
                let (r0, r1, r2) = (self.w3a_lq(m), self.w3a_lq(m + 0x10), self.w3a_lq(m + 0x20));
                let x = self.w3a_lq(self.ram.r32(s1 + 0xd0));
                let o: [f32; 4] = std::array::from_fn(|c| (r0[c] * x[0] + r1[c] * x[1]) + r2[c] * x[2]);
                self.w3a_sq(sp + 0x50, o);
                let v = vadd(self.w3a_lq(sp + 0x160), self.w3a_lq(sp + 0x50));
                self.w3a_sq(sp + 0x160, v);
                let d = self.ram.r32(s1 + 0xd0).wrapping_add(0x10);
                set_d0(self, d);
                for i in self.w3a_range(s1, idx) {
                    self.f_170454(self.w3a_node(s1, i), sp + 0x160);
                }
            }
            39 => {
                let idx = iw(self, 0);
                set_d0(self, p.wrapping_add(8));
                for i in self.w3a_range(s1, idx) {
                    let n = self.w3a_node(s1, i).wrapping_add(0x70);
                    // VSUB / VADD.w / VMR32: the identity, its rows stored from the last
                    self.w3a_sq(n + 0x30, [0.0, 0.0, 0.0, 1.0]);
                    self.w3a_sq(n + 0x20, [0.0, 0.0, 1.0, 0.0]);
                    self.w3a_sq(n + 0x10, [0.0, 1.0, 0.0, 0.0]);
                    self.w3a_sq(n, [1.0, 0.0, 0.0, 0.0]);
                }
            }
            40 => {
                let s0 = h(self, 0);
                let k = self.f_16e40c(self.w3a_node(s1, s0), h(self, 2) as u32);
                let d = self.ram.r32(s1 + 0xd0);
                let r = self.ram.r32(d.wrapping_add(4));
                set_d0(self, d.wrapping_add(8));
                let n = self.w3a_node(s1, s0);
                let v = (k << 6).wrapping_add(self.ram.r32(n.wrapping_add(0x1c)));
                self.ram.w32(Self::w3a_areg(s1, r), v);
            }
            _ => {}
        }
    }

    /// 0x1944e0's sub-command 15: the entries whose word is the inline kind: 0 the models' texture animation
    /// (0x1059f4, after the blend fix from a part's colour alpha, 0x111af0, and the flush); 2 the particles (+0xe4,
    /// 0x80 bytes each, while their count +0x1c lasts, counted when not paused) drawn as billboards (0x118688) with
    /// the 2D library's texture (0x1f4e1c from the set +0xd8), size, turn and colour slots set from each (the PRIM
    /// bits once, 0x111738), the depth offset its +0x68 (0x1e7c38); 1 nothing. One index: its texture animation.
    fn w3a_model_anim(&mut self, s1: u32, p: u32, sp: u32) {
        let s2i = self.ram.ri16(p) as i32;
        let s0 = self.ram.ri16(p + 2) as i32 as u32;
        let s4 = self.ram.r32(p + 4);
        let first = self.w3a_node(s1, 0);
        let s5 = self.f_16e44c(first, s0);
        let first = self.w3a_node(s1, 0);
        let k = self.f_16e40c(first, s0);
        self.ram.w32(sp + 0x1b0, k);
        let d = self.ram.r32(s1 + 0xd0).wrapping_add(8);
        self.ram.w32(s1 + 0xd0, d);
        if s2i >= 0 {
            if self.ram.r32(self.w3a_entry(s1, s2i)) == 0 {
                let o = self.ram.r32(self.w3a_node(s1, s2i).wrapping_add(0x10));
                self.f_1059f4(o, s5);
            }
            return;
        }
        const G: u32 = 0x001f_4d70;
        let mut fp = false;
        let mut s2: i32 = 0;
        while s2 < self.ram.ri32(s1 + 0xdc) {
            let i = s2;
            s2 += 1;
            if self.ram.r32(self.w3a_entry(s1, i)) != s4 {
                continue;
            }
            match s4 {
                0 => {
                    let e = self.w3a_entry(s1, i);
                    let c = (self.ram.r32(sp + 0x1b0) << 4).wrapping_add(self.ram.r32(e.wrapping_add(0x10)));
                    let a2 = self.ram.rf32(c.wrapping_add(0xc)) as i32;
                    self.f_111af0(0, 5, a2 as i64 as u64);
                    self.f_11c2d8();
                    let o = self.ram.r32(self.w3a_node(s1, i).wrapping_add(0x10));
                    self.f_1059f4(o, s5);
                }
                2 => {
                    let ent = |m: &Machine| ((i as u32) << 7).wrapping_add(m.ram.r32(s1 + 0xe4));
                    let a0 = ent(self);
                    let n = self.ram.r32(a0 + 0x1c);
                    if n == 0 {
                        continue;
                    }
                    if self.ram.ri16(PAUSE) == 0 {
                        self.ram.w32(a0 + 0x1c, n.wrapping_sub(1));
                    }
                    if !fp {
                        fp = true;
                        self.f_111738(0, 1, 0);
                        let set = self.ram.r32(s1 + 0xd8);
                        let e = ent(self);
                        let tex = self.ram.r32(e + 4).wrapping_mul(0x24).wrapping_add(self.ram.r32(set.wrapping_add(0x2c)));
                        self.ram.w32(G + 0xac, tex);
                        self.ram.w32(G + 0x78, self.ram.r32(ent(self)));
                        self.ram.w32(G + 0x90, self.ram.r32(ent(self) + 0x10));
                        self.ram.w32(G + 0x94, self.ram.r32(ent(self) + 0x14));
                    }
                    let e = ent(self);
                    let slot = self.ram.r32(e + 4);
                    self.w3a_copy((slot << 4).wrapping_add(0x001f_4d90), e + 0x60);
                    self.ram.w32(G + 0x88, self.ram.r32(e + 8));
                    self.ram.w32(G + 0x8c, self.ram.r32(ent(self) + 0xc));
                    self.ram.wf32(G + 0x18, self.ram.rf32(ent(self) + 0x20));
                    self.ram.wf32(G + 0x1c, self.ram.rf32(ent(self) + 0x24));
                    self.ram.wf32(G + 0xa8, self.ram.ri32(ent(self) + 0x18) as f32);
                    let col = vftoi0(self.w3a_lq(ent(self) + 0x70));
                    for (j, c) in col.iter().enumerate() {
                        self.ram.wi32(sp + 0x20 + 4 * j as u32, *c);
                    }
                    let e = ent(self);
                    let cslot = (self.ram.r32(e + 4) << 2).wrapping_add(0x001f_4dd8);
                    let c = (self.ram.r32(sp + 0x24) << 8) | self.ram.r32(sp + 0x20) | (self.ram.r32(sp + 0x28) << 16) | (self.ram.r32(sp + 0x2c) << 24);
                    self.ram.w32(cslot, c);
                    let e = ent(self);
                    let hi = self.f_1e7c38(self.ram.rf32(e + 0x68));
                    let flags = (hi << 32) | self.ram.r32(G + 0x78) as u64;
                    let colour = self.ram.r32((self.ram.r32(e + 4) << 2).wrapping_add(0x001f_4dd8));
                    self.f_118688(flags, e + 0x60, 0, colour);
                }
                _ => {}
            }
        }
    }
}
