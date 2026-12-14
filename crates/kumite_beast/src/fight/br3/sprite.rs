//! The PS2 game's 2D sprites (engine addition): a sprite is a task of 0x120 bytes made from a record in a script
//! (`create`), stepped once a frame by its animation (`animate`, the record stream after it) and drawn (`draw`).
//!
//! State: in the RAM (the sprite tasks)
//!
//! A sprite (offsets): +0 state (0 new, 1 running, 0xf0 / 0xf1 ending), +4 flags, +8 the script's VM context, +0xc
//! its texture set, +0x10 its texture entry, +0x14 the image's index, +0x18 the animation's loop mark, +0x1c the
//! animation's next command, +0x20 / +0x24 waits, +0x28 the colour fade's frames, +0x2c the rotation's, +0x30 the
//! scale's, +0x34 draw flags, +0x38 / +0x3c / +0x40 / +0x44 u, v, w, h, +0x50 position (x, y, z, w), +0x60 scale x,
//! +0x64 its step, +0x68 scale y, +0x6c its step, +0x70 rotation, +0x74 its step, +0x78 colour (RGBA, 0x80 = 1), +0x7c
//! the colour fade's target, +0x88 text, +0x8c the bounds' script, +0x90 the motion's mode, +0x94 its frames, +0x98
//! its countdown, +0xa0 target, +0xb0 velocity, +0xc0 centre, +0xd0 radius, +0xe0 angles, +0xf0 their steps, +0x100
//! gravity, +0x110 bounds.
//!
//! Flags: 1 hidden, 2 / 4 / 8 / 0x10 / 0x40 the primitive (`draw`), 0x20 / 0x1000 text, 0x10000 animated, 0x20000
//! fading, 0x40000 rotating, 0x80000 scaling, 0x100000 moving, 0x200000 falling, 0x400000 the animation is done,
//! 0x1000000 the bounds watched.
//!
//! The animation's commands (word, then its arguments): 1 a frame [u, v, w, h, wait] (waits), 2 a colour [frames,
//! RGBA], 4 a rotation [frames, angle], 8 a scale [frames, x, y], 0x10 a motion [frames, mode, …], 0x20 copy a
//! vector, 0x40 / 0x80 a loop's start and its jump back, 0x100 a jump, 0x200 a random jump, 0x400 wait n, 0x800 wait
//! a random time, 0x1000 / 0x2000 set / clear flags, 0x4000 / 0x8000 set / clear draw flags, 0x10000 / 0x20000
//! text, 0x40000 a jump on a pad's buttons, 0x80000 watch bounds, 0x100000 the image, 0x200000 done (waits),
//! 0x400000 the sprite ends.

use super::Machine;
use super::draw::{Draw2d, TexRef};
use super::task;

/// The update function the game stores for a sprite.
pub const UPDATE_SPRITE: u32 = 0x001a_c640;
/// The sine table's pointer (16384 entries over a turn) and the gravity's step.
pub(super) const SINE_TABLE: u32 = 0x0020_c4d4;
const GRAVITY: u32 = 0x0020_c2c4;
/// The draw state the primitives share: offsets x, y (`ORIGIN`), the screen's offset in GS coordinates (`SCREEN`), the
/// field / frame flag, the PRIM bits, the Q.
const ORIGIN: u32 = 0x001f_4d80;
const SCREEN: u32 = 0x001f_41b4;
const FRAME_MODE: u32 = 0x001f_420f;
const PRIM_BITS: u32 = 0x001f_4e10;
/// Pads: 1's pressed mask, 2's, all.
const PAD1_PRESS: u32 = 0x001f_4c3a;
const PAD2_PRESS: u32 = 0x001f_4c7a;
const PADS_PRESS: u32 = 0x001f_4d3a;
/// A sprite's flag bits.
/// The UI fonts' texture entries (the UI set's images 0..3, `title`), the glyphs' characters in atlas order, their
/// widths (24- and 32-pixel fonts) and the text colours (`\b` digit).
const UI_FONTS: u32 = 0x0021_0700;
const GLYPHS: u32 = 0x001f_76b8;
const FONT_WIDTHS_24: u32 = 0x001f_7768;
const FONT_WIDTHS_32: u32 = 0x001f_79e8;
const TEXT_COLOURS: u32 = 0x001f_7b68;
const F_ANIMATED: u32 = 0x10000;
const F_FADE: u32 = 0x20000;
const F_ROTATE: u32 = 0x40000;
const F_SCALE: u32 = 0x80000;
const F_MOVE: u32 = 0x100000;
const F_FALL: u32 = 0x200000;
const F_DONE: u32 = 0x400000;
const F_BOUNDS: u32 = 0x1000000;

impl Machine {
    /// The maths tables and the unit matrix the game makes at its start (0x120950: the sines are the heap's first
    /// block).
    pub fn build_sine_table(&mut self) {
        self.f_120950();
    }

    /// sin of a game angle (0x10000 a turn), as the game reads its table.
    fn sine(&self, a: f32) -> f32 {
        let t = self.ram.r32(SINE_TABLE);
        let i = (a.round() as i32).wrapping_add(2) as u32 & 0xfffc;
        self.ram.rf32(t + i)
    }

    fn cosine(&self, a: f32) -> f32 {
        let t = self.ram.r32(SINE_TABLE);
        let i = ((((a.round() as i32).wrapping_add(2)) >> 2) as u32).wrapping_add(0x1000) & 0x3fff;
        self.ram.rf32(t + 4 * i)
    }

    /// A sprite from the record at `def` [flags, image, u, v, w, h, RGBA] with the texture set `set`, of the script
    /// `ctx`, in task priority 0x19 + `layer` (at the bucket's front with `front`), at `pos`, scaled by `scale` (both
    /// addresses of vectors): the sprite's address.
    pub fn sprite_create(&mut self, def: u32, set: u32, ctx: u32, layer: i32, pos: u32, scale: u32, front: bool) -> u32 {
        let s = if front {
            task::create_front(&mut self.ram, layer + 0x19, UPDATE_SPRITE, 0x120)
        } else {
            task::create(&mut self.ram, layer + 0x19, UPDATE_SPRITE, 0x120)
        };
        if s == 0 {
            return 0;
        }
        let r = |m: &Self, k: u32| m.ram.r32(def + 4 * k);
        self.ram.w32(s, 0);
        let flags = r(self, 0);
        self.ram.w32(s + 4, flags);
        self.ram.w32(s + 8, ctx);
        if flags & 0xc0 == 0 {
            self.ram.w32(s + 0xc, set);
            let table = self.ram.r32(set + super::texsets::R_TABLE);
            self.ram.w32(s + 0x10, r(self, 1).wrapping_mul(0x24).wrapping_add(table));
            self.ram.w32(s + 0x14, r(self, 1));
            self.ram.w32(s + 0x38, r(self, 2));
            self.ram.w32(s + 0x3c, r(self, 3));
        }
        self.ram.w32(s + 0x34, 0);
        self.ram.w32(s + 0x1c, 0);
        self.ram.w32(s + 0x40, r(self, 4));
        self.ram.w32(s + 0x44, r(self, 5));
        for k in 0..3 {
            self.ram.w32(s + 0x50 + 4 * k, self.ram.r32(pos + 4 * k));
        }
        self.ram.w32(s + 0x60, self.ram.r32(scale));
        self.ram.w32(s + 0x68, self.ram.r32(scale + 4));
        self.ram.w32(s + 0x70, 0);
        self.ram.w32(s + 0x78, r(self, 6));
        for o in [0x20u32, 0x90, 0x98, 0x94, 0x24, 0x28, 0x2c, 0x30, 0x88] {
            self.ram.w32(s + o, 0);
        }
        s
    }

    /// A sprite task's frame (`msg` 0): new → running; running: its animation (not while the game is paused) and its
    /// draw; ending: removed. `msg` & 1: told to end.
    pub fn update_sprite_task(&mut self, s: u32, msg: u32) -> bool {
        if msg != 0 {
            if msg & 1 != 0 {
                self.ram.w32(s, 0xf0);
                return true;
            }
            return false;
        }
        match self.ram.r32(s) {
            0 => self.ram.w32(s, 1),
            1 => {
                if self.ram.r32(super::ram_map::SYSTEM_VARIABLES[0xb]) == 0 {
                    self.sprite_animate(s);
                }
                // (a 4-fighter fight leaves some of the game's HUD out, `multi_hud`)
                if self.multi.is_none() || !self.multi_hud_hides(s) {
                    self.sprite_draw(s);
                }
            }
            0xf0 | 0xf1 => {
                self.ram.w32(s, 0xf1);
                task::remove(&mut self.ram, s);
            }
            _ => {}
        }
        false
    }

    fn code_base_of(&self, s: u32) -> u32 {
        let ctx = self.ram.r32(s + 8);
        self.ram.r32(self.ram.r32(ctx + 0x10) + 0x5c)
    }

    fn rand_unit(&mut self) -> f32 {
        self.rand() as f32 * 4.656_613e-10
    }

    /// A random point in the box [lo, hi] (the command's floats at `c` + `lo_at`, + `lo_at` + 0xc).
    fn rand_in(&mut self, c: u32, lo_at: u32) -> [f32; 3] {
        let mut v = [0.0; 3];
        for (k, x) in v.iter_mut().enumerate() {
            let lo = self.ram.rf32(c + lo_at + 4 * k as u32);
            let hi = self.ram.rf32(c + lo_at + 0xc + 4 * k as u32);
            *x = (hi - lo) * self.rand_unit() + lo;
        }
        v
    }

    fn f(&self, a: u32) -> f32 {
        self.ram.rf32(a)
    }

    fn set3(&mut self, a: u32, v: [f32; 3]) {
        for (k, x) in v.iter().enumerate() {
            self.ram.wf32(a + 4 * k as u32, *x);
        }
    }

    fn get3(&self, a: u32) -> [f32; 3] {
        [self.f(a), self.f(a + 4), self.f(a + 8)]
    }

    /// The orbit's position from its centre, radii and angles.
    fn orbit(&mut self, s: u32) {
        let (c, r, a) = (self.get3(s + 0xc0), self.get3(s + 0xd0), self.get3(s + 0xe0));
        let x = self.sine(a[0]) * r[0] + c[0];
        let y = c[1] - self.cosine(a[1]) * r[1];
        let z = self.cosine(a[2]) * r[2] + c[2];
        self.set3(s + 0x50, [x, y, z]);
    }

    /// One frame of a sprite's animation (module header).
    pub fn sprite_animate(&mut self, s: u32) {
        if self.ram.r32(s + 0x1c) == 0 {
            return;
        }
        let flags = self.ram.r32(s + 4);
        if self.ram.r32(s + 0x20) != 0 {
            self.ram.w32(s + 0x20, self.ram.r32(s + 0x20) - 1);
        } else if flags & (F_ANIMATED | F_DONE) == F_ANIMATED {
            if self.ram.r32(s + 0x24) != 0 {
                self.ram.w32(s + 0x24, self.ram.r32(s + 0x24) - 1);
            } else {
                self.sprite_commands(s);
            }
        }
        self.sprite_continuous(s);
    }

    /// The animation's commands from +0x1c until one waits (module header).
    fn sprite_commands(&mut self, s: u32) {
        let mut guard = 0;
        loop {
            guard += 1;
            if guard > 10_000 {
                log::warn!("br3 sprite {s:#x}: its animation does not wait");
                return;
            }
            let c = self.ram.r32(s + 0x1c);
            let cmd = self.ram.r32(c);
            let w = |m: &Self, k: u32| m.ram.r32(c + 4 * k);
            let advance = |m: &mut Self, n: u32| m.ram.w32(s + 0x1c, c + n);
            let flags = self.ram.r32(s + 4);
            match cmd {
                1 => {
                    for k in 0..4 {
                        self.ram.w32(s + 0x38 + 4 * k, w(self, 1 + k));
                    }
                    self.ram.w32(s + 0x24, w(self, 5));
                    advance(self, 0x18);
                    return;
                }
                2 => {
                    let frames = w(self, 1);
                    self.ram.w32(s + 0x28, frames);
                    self.ram.w32(s + 0x7c, w(self, 2));
                    if frames != 0 {
                        self.ram.w32(s + 4, flags | F_FADE);
                    } else {
                        self.ram.w32(s + 0x78, w(self, 2));
                    }
                    advance(self, 0xc);
                }
                4 => {
                    let frames = w(self, 1) as i32;
                    self.ram.wi32(s + 0x2c, frames);
                    let to = w(self, 2) as i32 as f32;
                    self.ram.wf32(s + 0x74, to / frames as f32);
                    if frames == 0 {
                        self.ram.wf32(s + 0x70, to);
                    } else {
                        self.ram.w32(s + 4, flags | F_ROTATE);
                    }
                    advance(self, 0xc);
                }
                8 => {
                    let frames = w(self, 1) as i32;
                    self.ram.wi32(s + 0x30, frames);
                    if frames == 0 {
                        self.ram.w32(s + 0x60, w(self, 2));
                        self.ram.w32(s + 0x68, w(self, 3));
                        self.ram.w32(s + 4, flags & !F_SCALE);
                    } else {
                        self.ram.wf32(s + 0x64, f32::from_bits(w(self, 2)) / frames as f32);
                        self.ram.wf32(s + 0x6c, f32::from_bits(w(self, 3)) / frames as f32);
                        self.ram.w32(s + 4, flags | F_SCALE);
                    }
                    advance(self, 0x10);
                }
                0x10 => {
                    let n = self.sprite_motion(s, c);
                    if n == 0 {
                        return;
                    }
                    advance(self, n);
                }
                0x20 => {
                    let slot = |i: u32| s + [0x50, 0xa0, 0xb0, 0xc0, 0xd0, 0xe0, 0xf0, 0x100][(i & 7) as usize];
                    let (to, from) = (slot(w(self, 1)), slot(w(self, 2)));
                    let v = (self.ram.r32(from), self.ram.r32(from + 4));
                    self.ram.w32(to, v.0);
                    self.ram.w32(to + 4, v.1);
                    advance(self, 0xc);
                }
                0x40 => {
                    self.ram.w32(s + 0x1c, c + 4);
                    self.ram.w32(s + 0x18, c + 4);
                }
                0x80 => self.ram.w32(s + 0x1c, self.ram.r32(s + 0x18)),
                0x100 => {
                    let base = self.code_base_of(s);
                    self.ram.w32(s + 0x1c, w(self, 1).wrapping_add(base));
                }
                0x200 => {
                    let r = ((self.rand() & 0x7fff) as i32 * 100) >> 15;
                    if w(self, 1) as i32 <= r {
                        advance(self, 0xc);
                    } else {
                        let base = self.code_base_of(s);
                        self.ram.w32(s + 0x1c, w(self, 2).wrapping_add(base));
                    }
                }
                0x400 => {
                    self.ram.w32(s + 0x20, w(self, 1));
                    advance(self, 8);
                    return;
                }
                0x800 => {
                    let (lo, hi) = (w(self, 1) as i32, w(self, 2) as i32);
                    let t = (hi - lo).wrapping_mul((self.rand() & 0x7fff) as i32);
                    let t = if t < 0 { t + 0x7fff } else { t };
                    self.ram.wi32(s + 0x20, (t >> 15) + lo);
                    advance(self, 0xc);
                    return;
                }
                0x1000 => {
                    self.ram.w32(s + 4, flags | w(self, 1));
                    advance(self, 8);
                }
                0x2000 => {
                    self.ram.w32(s + 4, flags & !w(self, 1));
                    advance(self, 8);
                }
                0x4000 => {
                    self.ram.w32(s + 0x34, self.ram.r32(s + 0x34) | w(self, 1));
                    advance(self, 8);
                }
                0x8000 => {
                    self.ram.w32(s + 0x34, self.ram.r32(s + 0x34) & !w(self, 1));
                    advance(self, 8);
                }
                0x10000 | 0x20000 => {
                    self.ram.w32(s + 0x88, c + 4);
                    self.ram.wf32(s + 0x5c, 1.0);
                    let end = self.after_string(c + 4);
                    self.ram.w32(s + 0x1c, end);
                }
                0x40000 => {
                    let mask = match w(self, 1) {
                        0 => self.ram.r16(PAD1_PRESS) as u32,
                        1 => self.ram.r16(PAD2_PRESS) as u32,
                        2 => self.ram.r16(PADS_PRESS) as u32,
                        _ => 0,
                    };
                    if mask & w(self, 2) == 0 {
                        advance(self, 0x10);
                    } else {
                        let base = self.code_base_of(s);
                        self.ram.w32(s + 0x1c, w(self, 3).wrapping_add(base));
                    }
                }
                0x80000 => {
                    self.ram.w32(s + 0x8c, w(self, 1));
                    for k in 0..3 {
                        self.ram.w32(s + 0x110 + 4 * k, w(self, 2 + k));
                    }
                    self.ram.w32(s + 4, flags | F_BOUNDS);
                    advance(self, 0x14);
                }
                0x100000 => {
                    let i = w(self, 1);
                    self.ram.w32(s + 0x14, i);
                    let set = self.ram.r32(s + 0xc);
                    let table = self.ram.r32(set + super::texsets::R_TABLE);
                    self.ram.w32(s + 0x10, i.wrapping_mul(0x24).wrapping_add(table));
                    advance(self, 8);
                }
                0x200000 => {
                    self.ram.w32(s + 4, flags | F_DONE);
                    return;
                }
                0x400000 => {
                    self.ram.w32(s, 0xf0);
                    return;
                }
                // any other word ends the frame's run, as the game's (0x1acc78: its switch's default)
                _ => return,
            }
        }
    }

    /// A motion command at `c` (module header): its length, 0 for a mode the port does not run yet.
    fn sprite_motion(&mut self, s: u32, c: u32) -> u32 {
        let frames = self.ram.ri32(c + 4);
        let mode = self.ram.r32(c + 8);
        self.ram.w32(s + 0x90, mode);
        self.ram.wi32(s + 0x94, frames);
        let v = c + 0xc;
        let flags = self.ram.r32(s + 4);
        let moving = |m: &mut Self, counter: i32| {
            m.ram.wi32(s + 0x98, counter);
            m.ram.w32(s + 4, m.ram.r32(s + 4) | F_MOVE);
        };
        let stop = |m: &mut Self| {
            m.ram.w32(s + 0x98, 0);
            m.ram.w32(s + 4, m.ram.r32(s + 4) & !F_MOVE);
        };
        let pos = self.get3(s + 0x50);
        let centre = self.get3(s + 0xc0);
        if mode & 1 != 0 {
            let to = self.get3(v);
            if frames == 0 {
                self.set3(s + 0x50, to);
                stop(self);
            } else {
                let n = frames as f32;
                self.set3(s + 0xb0, [(to[0] - pos[0]) / n, (to[1] - pos[1]) / n, (to[2] - pos[2]) / n]);
                moving(self, frames);
            }
            return 0x18;
        }
        if mode & 2 != 0 {
            let to = self.get3(v);
            if frames == 0 {
                self.set3(s + 0x50, to);
                stop(self);
            } else {
                self.set3(s + 0xa0, to);
                moving(self, frames << 2);
            }
            return 0x18;
        }
        if mode & 0xc != 0 {
            // an orbit: centre, radii, then the angles (ints); 4 at a constant speed, 8 easing to them
            self.set3(s + 0xc0, self.get3(v));
            self.set3(s + 0xd0, self.get3(v + 0xc));
            let ang = [self.ram.ri32(c + 0x24) as f32, self.ram.ri32(c + 0x28) as f32, self.ram.ri32(c + 0x2c) as f32];
            if frames == 0 {
                self.set3(s + 0xe0, ang);
                self.orbit(s);
                stop(self);
            } else if mode & 4 != 0 {
                let n = frames as f32;
                self.set3(s + 0xf0, [ang[0] / n, ang[1] / n, ang[2] / n]);
                moving(self, frames);
            } else {
                self.set3(s + 0xf0, ang);
                moving(self, frames << 2);
            }
            return 0x30;
        }
        if mode & 0x10 != 0 {
            let r = self.rand_in(c, 0xc);
            self.set3(s + 0xa0, [r[0] + pos[0], r[1] + pos[1], r[2] + pos[2]]);
            moving(self, frames << 2);
            return 0x24;
        }
        if mode & 0x20 != 0 {
            let r = self.rand_in(c, 0xc);
            let n = frames as f32;
            self.set3(s + 0xb0, [r[0] / n, r[1] / n, r[2] / n]);
            moving(self, frames);
            return 0x24;
        }
        if mode & 0x40 != 0 {
            self.set3(s + 0x100, self.get3(v));
            self.ram.w32(s + 4, flags | F_FALL);
            return 0x18;
        }
        if mode & 0x180 != 0 {
            // relative to a fighter's bone (0x1ad474..0x1ad704): the fighter of the side +0xc (the battle manager's
            // +0x270 slots), its model object's (+0x110) slot +0x10 (0x16e40c); a random point of the box +0x14 ..
            // +0x20 turned by the slot's matrix (its three axes, VMULAx / VMADDAy / VMADDz on all four lanes) into
            // +0xa0; 0x80 a velocity of it over the frames, 0x100 a target of it from the sprite's place
            let side = self.ram.r32(c + 0xc);
            let fighter = self.ram.r32(0x001f_5288u32.wrapping_add(side << 2).wrapping_add(0x270));
            let model = self.ram.r32(fighter + 0x110);
            let slot = self.f_16e40c(model, self.ram.r32(c + 0x10));
            // ((hi - lo) x rand) x 2^-31 + lo, a rand drawn before each lane (the program's order of operations)
            let mut r = [0.0f32; 3];
            for (k, v) in r.iter_mut().enumerate() {
                let x = self.rand() as i32 as f32;
                let lo = self.ram.rf32(c + 0x14 + 4 * k as u32);
                let hi = self.ram.rf32(c + 0x20 + 4 * k as u32);
                *v = (hi - lo) * x * f32::from_bits(0x3000_0000) + lo;
            }
            let m = (slot << 6).wrapping_add(self.ram.r32(model + 0x1c));
            let (a, b, d) = (self.ram.rv4(m), self.ram.rv4(m + 0x10), self.ram.rv4(m + 0x20));
            let mut t: [f32; 4] = std::array::from_fn(|k| a[k] * r[0] + b[k] * r[1] + d[k] * r[2]);
            let counter = if mode & 0x80 != 0 {
                self.ram.wv4(s + 0xa0, t);
                let n = frames as f32;
                let div = super::prog::ps2_div;
                self.set3(s + 0xb0, [div(t[0], n), div(t[1], n), div(t[2], n)]);
                frames
            } else {
                for (k, v) in t.iter_mut().take(3).enumerate() {
                    *v += pos[k];
                }
                self.ram.wv4(s + 0xa0, t);
                frames << 2
            };
            moving(self, counter);
            return 0x2c;
        }
        if mode & 0x200 != 0 {
            let d = self.get3(v);
            if frames == 0 {
                self.set3(s + 0x50, [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]);
                stop(self);
            } else {
                let n = frames as f32;
                self.set3(s + 0xb0, [d[0] / n, d[1] / n, d[2] / n]);
                moving(self, frames);
            }
            return 0x18;
        }
        if mode & 0x400 != 0 {
            let r = self.rand_in(c, 0xc);
            let to = [r[0] + centre[0], r[1] + centre[1], r[2] + centre[2]];
            if frames != 0 {
                let n = frames as f32;
                self.set3(s + 0xb0, [(to[0] - pos[0]) / n, (to[1] - pos[1]) / n, (to[2] - pos[2]) / n]);
                moving(self, frames);
            } else {
                self.set3(s + 0x50, to);
                stop(self);
            }
            return 0x24;
        }
        if mode & 0x800 != 0 {
            let r = self.rand_in(c, 0xc);
            let to = [r[0] + centre[0], r[1] + centre[1], r[2] + centre[2]];
            if frames == 0 {
                self.set3(s + 0x50, to);
                stop(self);
            } else {
                self.set3(s + 0xa0, to);
                moving(self, frames << 2);
            }
            return 0x24;
        }
        if mode & 0x1000 != 0 {
            let r = self.rand_in(c, 0xc);
            self.set3(s + 0x100, r);
            self.ram.w32(s + 4, flags | F_FALL);
            return 0x24;
        }
        0x24
    }

    /// What runs every frame after the commands: the fade, the rotation, the scale, the motion, the fall, the bounds.
    fn sprite_continuous(&mut self, s: u32) {
        let flags = self.ram.r32(s + 4);
        if flags & F_FADE != 0 {
            let n = self.ram.ri32(s + 0x28);
            if n == 0 {
                self.ram.w32(s + 0x78, self.ram.r32(s + 0x7c));
                self.ram.w32(s + 4, self.ram.r32(s + 4) & !F_FADE);
            } else {
                for k in 0..4 {
                    let (cur, to) = (self.ram.r8(s + 0x78 + k) as i32, self.ram.r8(s + 0x7c + k) as i32);
                    self.ram.w8(s + 0x78 + k, (cur + (to - cur) / n) as u8);
                }
                self.ram.wi32(s + 0x28, n - 1);
            }
        }
        let flags = self.ram.r32(s + 4);
        if flags & F_ROTATE != 0 {
            let n = self.ram.ri32(s + 0x2c);
            if n == 0 {
                self.ram.w32(s + 4, flags & !F_ROTATE);
            } else {
                self.ram.wf32(s + 0x70, self.f(s + 0x70) + self.f(s + 0x74));
                self.ram.wi32(s + 0x2c, n - 1);
            }
        }
        let flags = self.ram.r32(s + 4);
        if flags & F_SCALE != 0 {
            let n = self.ram.ri32(s + 0x30);
            if n == 0 {
                self.ram.w32(s + 4, flags & !F_SCALE);
            } else {
                self.ram.wf32(s + 0x60, self.f(s + 0x60) + self.f(s + 0x64));
                self.ram.wf32(s + 0x68, self.f(s + 0x68) + self.f(s + 0x6c));
                self.ram.wi32(s + 0x30, n - 1);
            }
        }
        let flags = self.ram.r32(s + 4);
        if flags & F_MOVE != 0 {
            let n = self.ram.ri32(s + 0x98);
            if n == 0 {
                self.ram.w32(s + 4, flags & !F_MOVE);
            } else {
                let mode = self.ram.r32(s + 0x90);
                let pos = self.get3(s + 0x50);
                if mode & 0x6a1 != 0 {
                    let v = self.get3(s + 0xb0);
                    self.set3(s + 0x50, [pos[0] + v[0], pos[1] + v[1], pos[2] + v[2]]);
                } else if mode & 0x912 != 0 {
                    let to = self.get3(s + 0xa0);
                    let k = self.ram.ri32(s + 0x94) as f32;
                    self.set3(s + 0x50, [(to[0] - pos[0]) / k + pos[0], (to[1] - pos[1]) / k + pos[1], (to[2] - pos[2]) / k + pos[2]]);
                } else if mode & 4 != 0 {
                    self.orbit(s);
                    let (a, d) = (self.get3(s + 0xe0), self.get3(s + 0xf0));
                    self.set3(s + 0xe0, [a[0] + d[0], a[1] + d[1], a[2] + d[2]]);
                } else if mode & 8 != 0 {
                    self.orbit(s);
                    let (a, to) = (self.get3(s + 0xe0), self.get3(s + 0xf0));
                    let k = self.ram.ri32(s + 0x94) as f32;
                    self.set3(s + 0xe0, [(to[0] - a[0]) / k + a[0], (to[1] - a[1]) / k + a[1], (to[2] - a[2]) / k + a[2]]);
                }
                self.ram.wi32(s + 0x98, n - 1);
            }
        }
        let flags = self.ram.r32(s + 4);
        if flags & F_FALL != 0 {
            self.ram.wf32(s + 0x54, self.f(s + 0x54) + self.f(s + 0x104));
            self.ram.wf32(s + 0x104, self.f(s + 0x104) + self.f(GRAVITY));
        }
        if self.ram.r32(s + 4) & F_BOUNDS != 0 {
            let (lo, pos) = (self.get3(s + 0x110), self.get3(s + 0x50));
            let outside = (0..3).filter(|&k| lo[k] != 0.0 && pos[k] < lo[k]).count();
            if outside == 0 {
                let ctx = self.ram.r32(s + 8);
                let data = self.ram.r32(ctx + 0x20);
                let t = task::create(&mut self.ram, 0xc, super::ram_map::UPDATE_SCRIPT, 0x2c);
                if t != 0 {
                    self.ram.w32(t, 0);
                    self.ram.w32(t + 4, 0);
                    self.init_script(t, data, 0, self.ram.r32(s + 0x8c));
                    let v = self.ram.r32(t + 0x18);
                    for k in 0..3 {
                        self.ram.w32(v + 0x68 + 4 * k, self.ram.r32(s + 0x50 + 4 * k));
                    }
                    *self.unported.entry((0xfa, 0x01)).or_insert(0) += 1;
                }
                self.ram.w32(s + 4, self.ram.r32(s + 4) & !F_BOUNDS);
            }
        }
    }

    /// A sprite's draw (module header): its primitive by its flags; hidden (flag 1) draws nothing.
    pub fn sprite_draw(&mut self, s: u32) {
        let flags = self.ram.r32(s + 4);
        if flags & 1 != 0 {
            return;
        }
        if flags & 0x20 != 0 && self.ram.r32(s + 0x88) != 0 {
            self.sprite_text(s);
            return;
        }
        if flags & 0x1000 != 0 && self.ram.r32(s + 0x88) != 0 {
            // the system font's text (0x1ac708's branch): no shadow colour (0x1f3f38 -1), the sprite's colour
            // (0x1f3f54), its place plus the display's offset as the text cursor (0x1f4c0a / 0x1f4c14 x, 0x1f4c16 y),
            // its scale (0x1f3f3c / 0x1f3f40), then the text drawn (0x1112f0) and the packet sent (0x11c2d8)
            let rnd = |v: f32| v.round() as i32;
            self.ram.w32(0x001f_3f38, 0xffff_ffff);
            self.ram.w32(0x001f_3f54, self.ram.r32(s + 0x78));
            let x = (rnd(self.f(s + 0x50)) as i16).wrapping_add(self.ram.r16(0x001f_41b8) as i16) as u16;
            self.ram.w16(0x001f_4c0a, x);
            let y = (rnd(self.f(s + 0x54)) as i16).wrapping_add(self.ram.r16(0x001f_41ba) as i16) as u16;
            self.ram.w16(0x001f_4c16, y);
            self.ram.w32(0x001f_3f3c, self.ram.r32(s + 0x60));
            self.ram.w32(0x001f_3f40, self.ram.r32(s + 0x68));
            self.ram.w16(0x001f_4c14, x);
            self.f_1112f0(self.ram.r32(s + 0x88));
            self.f_11c2d8();
            return;
        }
        let draw_flags = self.ram.r32(s + 0x34);
        let round = |v: f32| v.round() as i32;
        let screen_x = self.ram.r16(SCREEN + 4) as i16 as i32;
        let screen_y = self.ram.r16(SCREEN + 6) as i16 as i32;
        let x = round(self.f(s + 0x50)) + screen_x;
        let y = round(self.f(s + 0x54)) + screen_y;
        // (the GS's Z24 buffer keeps the low 24 bits, as the program's 2D library's draws, `bgfx`)
        let z = (round(self.f(s + 0x58)) + 0xff_ffff) as u32 & 0xff_ffff;
        let w = round(self.ram.ri32(s + 0x40) as f32 * self.f(s + 0x60));
        let h = round(self.ram.ri32(s + 0x44) as f32 * self.f(s + 0x68));
        let rgba = self.ram.r32(s + 0x78).to_le_bytes();
        let tex = self.ram.r32(s + 0x10);
        if flags & 6 != 0 {
            // the billboards at the 3D point +0x50 (as the game's 0x1ac708): the draw globals from the sprite, then
            // flag 4 the turned one (0x118688, the angle +0x70), flag 2 the unturned one (0x117f38, the Z +0x58)
            let g = 0x001f_4d70;
            self.ram.w32(g + 0x78, draw_flags);
            self.ram.w32(g + 0x18, self.ram.r32(s + 0x60));
            self.ram.w32(g + 0x1c, self.ram.r32(s + 0x68));
            for (k, o) in [(0x88u32, 0x38u32), (0x8c, 0x3c), (0x90, 0x40), (0x94, 0x44), (0xac, 0x10)] {
                self.ram.w32(g + k, self.ram.r32(s + o));
            }
            let colour = self.ram.r32(s + 0x78);
            if flags & 4 != 0 {
                self.ram.w32(g + 0x78, draw_flags | 0x80);
                self.ram.w32(g + 0xa8, self.ram.r32(s + 0x70));
                self.f_118688((draw_flags | 0x80) as u64, s + 0x50, 0, colour);
            } else {
                let z = self.f_1e7c38(self.f(s + 0x58)) as u32;
                self.f_117f38((z as u64) << 32 | draw_flags as u64, s + 0x50, 0, colour);
            }
        } else if flags & 8 != 0 {
            self.prim_scaled(draw_flags, x, y, z, w, h, rgba, tex, s);
        } else if flags & 0x10 != 0 {
            self.prim_turned(draw_flags | 0x80, x, y, z, w, h, rgba, tex, s, self.f(s + 0x70));
        } else if flags & 0x5e != 0 {
            *self.unported.entry((0xf8, (flags & 0x5e) as u8)).or_insert(0) += 1;
        }
    }

    /// The scaled sprite (module header): a w × h quad centred on (x, y), its UVs from +0x38.. (flipped by draw flags
    /// 0x20 / 0x40), the field's y halving unless draw flag 0x200 or the frame mode.
    #[allow(clippy::too_many_arguments)]
    fn prim_scaled(&mut self, df: u32, x: i32, y: i32, z: u32, w: i32, h: i32, rgba: [u8; 4], tex: u32, s: u32) {
        let uvwh = [self.ram.ri32(s + 0x38), self.ram.ri32(s + 0x3c), self.ram.ri32(s + 0x40), self.ram.ri32(s + 0x44)];
        self.prim_scaled_uv(df, x, y, z, w, h, rgba, tex, uvwh);
    }

    /// `prim_scaled` with the texture rectangle (u, v, w, h in texels) given.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prim_scaled_uv(&mut self, df: u32, x: i32, y: i32, z: u32, w: i32, h: i32, rgba: [u8; 4], tex: u32, uvwh: [i32; 4]) {
        let (ox, oy) = (self.ram.ri32(ORIGIN), self.ram.ri32(ORIGIN + 4));
        let x0 = x + ox - w / 2;
        let mut y0 = y + oy - h / 2;
        let mut y1 = y0 + h;
        let halved = df & 0x200 == 0 && self.ram.r8(FRAME_MODE) == 0;
        if halved {
            let off = self.ram.r16(SCREEN + 2) as i16 as i32;
            y0 = (y0 + off) / 2;
            y1 = (y1 + off) / 2;
        }
        let x1 = x0 + w;
        let (u, v) = (uvwh[0] * 16, uvwh[1] * 16);
        let (mut u0, mut u1) = (u, u + uvwh[2] * 16 - 1);
        let (mut v0, mut v1) = (v, v + uvwh[3] * 16 - 1);
        if df & 0x20 != 0 {
            std::mem::swap(&mut u0, &mut u1);
        }
        if df & 0x40 != 0 {
            std::mem::swap(&mut v0, &mut v1);
        }
        let texref = (tex != 0).then(|| self.tex_ref(tex)).flatten();
        let (fx0, fx1, fy0, fy1) = (x0 as f32, x1 as f32, y0 as f32, y1 as f32);
        let (fu0, fu1, fv0, fv1) = (u0 as f32 / 16.0, u1 as f32 / 16.0, v0 as f32 / 16.0, v1 as f32 / 16.0);
        self.draws.push(Draw2d {
            shade: None,
            xy: [[fx0, fy0], [fx1, fy0], [fx0, fy1], [fx1, fy1]],
            uv: [[fu0, fv0], [fu1, fv0], [fu0, fv1], [fu1, fv1]],
            tex: texref,
            rgba,
            tex_alpha: df & 0x1000 == 0,
            z,
            prim: self.ram.r32(PRIM_BITS) | 0x114,
            alpha: self.gs_alpha,
            halved,
        });
    }

    /// The turned sprite (draw flag 0x80: by `angle`, the game's 0x10000 a turn; else upright): a w × h quad centred
    /// on (x, y), its corners in 1/16 pixel from the sine table, their y scaled to the field's aspect (`TURN_Y_SCALE`).
    #[allow(clippy::too_many_arguments)]
    fn prim_turned(&mut self, df: u32, x: i32, y: i32, z: u32, w: i32, h: i32, rgba: [u8; 4], tex: u32, s: u32, angle: f32) {
        let (sn, cs) = if df & 0x80 == 0 { (self.sine(0.0), self.cosine(0.0)) } else { (self.sine(angle), self.cosine(angle)) };
        let (wf, hf) = ((w << 4) as f32, (h << 4) as f32);
        // each corner as the game computes it: in doubles, halved, truncated
        let half = |v: f32| (v as f64 * 0.5) as i32;
        let corners = [
            (half(-wf * cs + hf * sn), half(-wf * sn - hf * cs)),
            (half(wf * cs + hf * sn), half(wf * sn - hf * cs)),
            (half(-wf * cs - hf * sn), half(-wf * sn + hf * cs)),
            (half(wf * cs - hf * sn), half(wf * sn + hf * cs)),
        ];
        let k = self.f(super::ram_map::TURN_Y_SCALE);
        let mut cy = y;
        let halved = df & 0x200 == 0 && self.ram.r8(FRAME_MODE) == 0;
        if halved {
            cy = (cy + self.ram.r16(SCREEN + 2) as i16 as i32) / 2;
        }
        let (ox, oy) = (self.ram.ri32(ORIGIN), self.ram.ri32(ORIGIN + 4));
        let (cx16, cy16) = ((x + ox) * 16, (cy + oy) * 16);
        let xy = corners.map(|(dx, dy)| [(cx16 + dx) as f32 / 16.0, (cy16 + (dy as f32 * k).round() as i32) as f32 / 16.0]);
        let (u, v) = (self.ram.ri32(s + 0x38) * 16, self.ram.ri32(s + 0x3c) * 16);
        let (mut u0, mut u1) = (u, u + self.ram.ri32(s + 0x40) * 16 - 1);
        let (mut v0, mut v1) = (v, v + self.ram.ri32(s + 0x44) * 16 - 1);
        if df & 0x20 != 0 {
            std::mem::swap(&mut u0, &mut u1);
        }
        if df & 0x40 != 0 {
            std::mem::swap(&mut v0, &mut v1);
        }
        let (fu0, fu1, fv0, fv1) = (u0 as f32 / 16.0, u1 as f32 / 16.0, v0 as f32 / 16.0, v1 as f32 / 16.0);
        let texref = (tex != 0).then(|| self.tex_ref(tex)).flatten();
        self.draws.push(Draw2d {
            shade: None,
            xy,
            uv: [[fu0, fv0], [fu1, fv0], [fu0, fv1], [fu1, fv1]],
            tex: texref,
            rgba,
            tex_alpha: df & 0x1000 == 0,
            z,
            prim: self.ram.r32(PRIM_BITS) | 0x114,
            alpha: self.gs_alpha,
            halved,
        });
    }

    /// A text sprite in the UI fonts (sprite flag 0x20; module header): its font from +0x14 (bit 1 the 24-pixel font,
    /// 2 / 4 / 8 the 32-pixel ones, from the UI set's images), its colour +0x78, scaled by +0x60 / +0x68.
    fn sprite_text(&mut self, s: u32) {
        let font = self.ram.r32(s + 0x14);
        let pos = [self.f(s + 0x50), self.f(s + 0x54), self.f(s + 0x58)];
        let scale = [self.f(s + 0x60), self.f(s + 0x68)];
        let colour = self.ram.r32(s + 0x78);
        let text = self.ram.r32(s + 0x88);
        self.draw_text(font, pos, scale, colour, text);
    }

    /// A string at `p` in the UI font `font` (bit 1 the 24-pixel font, 2 / 4 / 8 the 32-pixel ones), at `pos` (screen
    /// x, y and depth), scaled, in `colour` (character 8 then a digit switches to one of the text colours).
    /// The width of the string at `p` in the UI font `font` at scale 1 (the glyphs' widths summed).
    pub fn text_width(&self, font: u32, p: u32) -> f32 {
        let widths = if font & 1 != 0 { FONT_WIDTHS_24 } else { FONT_WIDTHS_32 };
        let mut w = 0.0;
        let mut q = p;
        while self.ram.r8(q) != 0 && q < p + 512 {
            let c = self.ram.r8(q);
            if c == 8 {
                q += 2;
                continue;
            }
            let mut i = 0u32;
            while self.ram.r8(GLYPHS + i) != 0 && self.ram.r8(GLYPHS + i) != c {
                i += 1;
            }
            w += self.f(widths + 4 * i).round();
            q += 1;
        }
        w
    }

    pub fn draw_text(&mut self, font: u32, pos: [f32; 3], scale: [f32; 2], colour: u32, p: u32) {
        let (entry, cell, widths) = match font {
            f if f & 1 != 0 => (UI_FONTS, 0x18, FONT_WIDTHS_24),
            f if f & 2 != 0 => (UI_FONTS + 0x24, 0x20, FONT_WIDTHS_32),
            f if f & 4 != 0 => (UI_FONTS + 0x48, 0x20, FONT_WIDTHS_32),
            f if f & 8 != 0 => (UI_FONTS + 0x6c, 0x20, FONT_WIDTHS_32),
            _ => return,
        };
        let round = |v: f32| v.round() as i32;
        let [sx, sy] = scale;
        let screen_x = self.ram.r16(SCREEN + 4) as i16 as i32;
        let screen_y = self.ram.r16(SCREEN + 6) as i16 as i32;
        let x0 = round(pos[0]) + screen_x;
        let mut x = x0;
        let mut y = round(pos[1]) + screen_y;
        let z = (round(pos[2]) + 0xff_ffff) as u32 & 0xff_ffff;
        let (dw, dh) = (round(cell as f32 * sx), round(cell as f32 * sy));
        let mut colour = colour.to_le_bytes();
        let mut p = p;
        let mut guard = 0;
        while self.ram.r8(p) != 0 && guard < 512 {
            guard += 1;
            let c = self.ram.r8(p);
            if c == 8 {
                let k = (self.ram.r8(p + 1) as i32 - 0x30) as u32;
                colour = self.ram.r32(TEXT_COLOURS + 4 * k).to_le_bytes();
                p += 2;
                continue;
            }
            if c == b'\n' {
                x = x0;
                y += dh;
                p += 1;
                continue;
            }
            let mut i = 0u32;
            while self.ram.r8(GLYPHS + i) != 0 && self.ram.r8(GLYPHS + i) != c {
                i += 1;
            }
            let cw = round(self.f(widths + 4 * i));
            let (u, v) = ((i % 16) as i32 * cell + 1, (i / 16) as i32 * cell);
            let pad = (cell - cw) / 2;
            x = round(x as f32 - pad as f32 * sx);
            self.prim_scaled_uv(0, x, y, z, dw, dh, colour, entry, [u, v, cell, cell]);
            x = round(x as f32 + (cw + pad) as f32 * sx);
            p += 1;
        }
    }

    /// The set texture table and image index a texture entry belongs to (`texsets`).
    pub fn tex_ref(&self, entry: u32) -> Option<TexRef> {
        let (&table, _) = self.ti_copies.range(..=entry).next_back()?;
        let i = (entry - table) / 0x24;
        Some(TexRef { table, image: i })
    }
}
