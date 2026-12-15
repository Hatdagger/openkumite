//! The PS2 game's motion banks (`.MOT`, engine addition): loaded by name into the game's motion list (0x179be0),
//! their offsets made addresses (0x179c78); the game's motion code reads them in that form.
//!
//! State: in the RAM (the list at `COUNT`.., the banks in the pool)
//!
//! The list: [u16 count, u16 capacity] then the record pool and a head [1, next, prev] like the texture sets'
//! (`texsets`). A record: +0 the caller's flags, +4 its link [record, next, prev], +0x10 the bank, +0x14 its name
//! (its last 15 characters). A bank: +2 made (1 once relocated), +6 its motions' count, +8 its motions' table; a
//! motion: +2 its tracks' count, +4 its tracks (0x20 bytes each: +0x10 times, +0x14 values).

use super::heap;
use super::Machine;

const COUNT: u32 = 0x0020_f290;
const RECORDS: u32 = 0x0020_f294;
const HEAD: u32 = 0x0020_f298;
const HEAD_NEXT: u32 = 0x0020_f29c;
const HEAD_PREV: u32 = 0x0020_f2a0;

/// The name a bank is kept under (its last 15 characters).
fn bank_name(name: &str) -> &str {
    if name.len() > 15 {
        &name[name.len() - 15..]
    } else {
        name
    }
}

impl Machine {
    /// The motion list made for `capacity` banks (0x179934; the screens' starts make it).
    pub fn motions_init(&mut self, capacity: u16) {
        self.ram.w16(COUNT, 0);
        self.ram.w16(COUNT + 2, capacity);
        let pool = heap::records(&mut self.ram, capacity as u32, 0x24);
        self.ram.w32(RECORDS, pool);
        self.ram.w32(HEAD, 1);
        self.ram.w32(HEAD_NEXT, HEAD);
        self.ram.w32(HEAD_PREV, HEAD);
    }

    /// The loaded bank named `name`: its record, 0 when none (0x179e98).
    pub fn motion_find(&self, name: &str) -> u32 {
        let key = bank_name(name);
        let mut node = self.ram.r32(HEAD_PREV);
        loop {
            let rec = self.ram.r32(node);
            if rec <= 1 {
                return 0;
            }
            if self.ram.cstr(rec + 0x14) == key {
                return rec;
            }
            node = self.ram.r32(node + 8);
        }
    }

    /// `<name>.mot` loaded (or found loaded) with the caller's `flags`: its record, 0 when missing (0x179be0).
    pub fn motion_load(&mut self, name: &str, flags: u32) -> u32 {
        let found = self.motion_find(name);
        if found != 0 {
            return found;
        }
        let Some(bank) = self.load_file(&format!("{name}.mot")) else { return 0 };
        self.ram.w16(COUNT, self.ram.r16(COUNT).wrapping_add(1));
        let pool = self.ram.r32(RECORDS);
        let rec = heap::take_record(&mut self.ram, pool);
        if rec == 0 {
            log::warn!("br3: no motion bank record left for {name}");
            return 0;
        }
        let at = self.ram.r32(HEAD_NEXT);
        let node = rec + 4;
        let prev = self.ram.r32(at + 8);
        self.ram.w32(prev + 4, node);
        self.ram.w32(node, rec);
        self.ram.w32(node + 4, at);
        self.ram.w32(node + 8, prev);
        self.ram.w32(at + 8, node);
        self.ram.fill(rec + 0x14, 0, 16);
        self.ram.write(rec + 0x14, bank_name(name).as_bytes());
        self.ram.w32(rec + 0x10, bank);
        self.ram.w32(rec, flags);
        self.motion_relocate(bank);
        rec
    }

    /// A bank's offsets made addresses, once (0x179c78).
    fn motion_relocate(&mut self, b: u32) {
        if self.ram.r16(b + 2) != 0 {
            return;
        }
        self.ram.w16(b + 2, 1);
        let table = b.wrapping_add(self.ram.r32(b + 8));
        self.ram.w32(b + 8, table);
        for i in 0..self.ram.r16(b + 6) as i16 as i32 {
            let slot = table + 4 * i as u32;
            let off = self.ram.r32(slot);
            if off == 0 {
                continue;
            }
            let m = b.wrapping_add(off);
            self.ram.w32(slot, m);
            let tracks = m.wrapping_add(self.ram.r32(m + 4));
            self.ram.w32(m + 4, tracks);
            for k in 0..self.ram.r16(m + 2) as i16 as i32 {
                let t = tracks + 0x20 * k as u32;
                self.ram.w32(t + 0x10, m.wrapping_add(self.ram.r32(t + 0x10)));
                self.ram.w32(t + 0x14, m.wrapping_add(self.ram.r32(t + 0x14)));
            }
        }
    }
}

// ---- the motion players (0x177378..0x1797f0)
//
// A player (0x44 bytes, `P`): +0 flags (1 stopped, 2 at its end, 4 mirrored, 8 looping, 0x20 the root's motion into
// the object, 0x40 blending, 0x80 the pose kept, 0x100 only the slots of the flags' group 0xff0000, 0x200 the mirror
// to toggle, 0x400 slots remapped), +4 the model's bones, +8 its slots, +0xc the object's parts, +0x10 the time,
// +0x14 the step, +0x18 the blend's end, +0x1c the start, +0x20 the motion, +0x24 its number, +0x28 / +0x2c the
// slots' remaps (plain / mirrored), +0x30 the slots' count, +0x34 the slot map, +0x38 the object's matrix, +0x3c the
// banks, +0x40 their count.
//
// A slot (0xa0): +0 flags (0xff0000 its group, 0x100 / 0x200 / 0x400 translation x / y / z mirrored, 0x10 / 0x20 /
// 0x40 / 0x80 rotation x / y / z / twist mirrored, 0x800 off, 0x1000 the rotation's special form, 0x2000 the
// translation scaled by +4), +4 the scale, +0xc its part; then three channels (translation, scale, rotation) of 0x30:
// +0 flags (1 a track this motion, 2 blending from its value), +4 the key cursor, +8 the last time, +0xc the track,
// +0x10 the value, +0x20 the interpolator (`LINEAR` / `CUBIC`), +0x24 a key's size, +0x28 where the value goes.

/// The players' interpolators by the game's addresses (a track's keys: linear values or cubic coefficients).
const LINEAR: u32 = 0x0017_9298;
const CUBIC: u32 = 0x0017_9320;
/// The channels' defaults (translation 0, scale 1, rotation +Y) and their idle destinations.
const CHANNEL_DEFAULTS: u32 = 0x001f_6cf0;
const CHANNEL_SINKS: u32 = 0x001f_6d20;
/// The players' default step and start (1/60 s), the angle factor, the interpolators' shortest key gap.
const STEP: u32 = 0x0020_c1a8;
const START: u32 = 0x0020_c1ac;
const ANGLE: u32 = 0x0020_c1bc;
const GAP_LINEAR: u32 = 0x0020_c1c4;
const GAP_CUBIC: u32 = 0x0020_c1c8;

fn v4(ram: &super::ram::Ram, a: u32) -> [f32; 4] {
    std::array::from_fn(|k| ram.rf32(a + 4 * k as u32))
}

fn put_v4(ram: &mut super::ram::Ram, a: u32, v: [f32; 4]) {
    for (k, x) in v.iter().enumerate() {
        ram.wf32(a + 4 * k as u32, *x);
    }
}

fn lerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|k| a[k] * t + b[k] * (1.0 - t))
}

impl Machine {
    /// A player for object `o` (0x177378): `n` players' records with room for `banks` banks each; the first's
    /// address.
    pub fn motion_player(&mut self, o: u32, n: i32, banks: i32) -> u32 {
        let set = self.ram.r32(o + 0x10);
        let model = self.ram.r32(set + super::texsets::R_MODEL);
        let slots = self.ram.r32(model + 0x2c);
        let head = ((n * 0x44 + banks * 4 + 0xf) as u32) & !0xf;
        let p = heap::alloc(&mut self.ram, head + slots * 0xa0);
        if p == 0 {
            return 0;
        }
        self.ram.fill(p, 0, (head + slots * 0xa0) as usize);
        for k in 0..n.max(0) as u32 {
            let r = p + 0x44 * k;
            self.ram.w32(r, 2);
            self.ram.w32(r + 4, self.ram.r32(model + 0x1c));
            self.ram.w32(r + 8, p + head);
            self.ram.w32(r + 0xc, self.ram.r32(o + 0x14));
            self.ram.w32(r + 0x14, self.ram.r32(STEP));
            self.ram.w32(r + 0x30, slots);
            self.ram.w32(r + 0x34, self.ram.r32(model + 0x28));
            self.ram.w32(r + 0x38, o + 0x70);
            self.ram.w32(r + 0x3c, p + n as u32 * 0x44);
            self.ram.wi32(r + 0x40, banks);
        }
        // the slots at rest (0x1785d4)
        let map = self.ram.r32(model + 0x28);
        let parts = self.ram.r32(o + 0x14);
        for i in 0..slots {
            let s = p + head + 0xa0 * i;
            self.ram.w32(s, 0x10000);
            let k = self.ram.r16(map + 2 * i) as i16;
            self.ram.w32(s + 0xc, if k >= 0 { parts + 0xb0 * k as u32 } else { 0 });
            for c in 0..3u32 {
                let ch = s + 0x10 + 0x30 * c;
                let d = v4(&self.ram, CHANNEL_DEFAULTS + 0x10 * c);
                put_v4(&mut self.ram, ch + 0x10, d);
                self.ram.w32(ch + 0x28, CHANNEL_SINKS + 0x10 * c);
            }
        }
        p
    }

    /// Motion `index` started on player `p` (0x177510), blending in over `blend` seconds (0: the motion's own): the
    /// first bank holding it, its number in the banks (-1 when none).
    pub fn motion_start(&mut self, index: u32, p: u32, blend: f32) -> i32 {
        let start = self.ram.r32(START);
        self.ram.w32(p + 0x10, start);
        self.ram.w32(p + 0x1c, start);
        let f = self.ram.r32(p);
        if f & 0x200 != 0 {
            self.ram.w32(p, (f & !0x200) ^ 4);
        }
        for k in 0..self.ram.ri32(p + 0x40).max(0) as u32 {
            let bank = self.ram.r32(self.ram.r32(p + 0x3c) + 4 * k);
            if self.motion_set(blend, p, bank, index as i32) {
                return k as i32;
            }
        }
        -1
    }

    /// Motion `index` of `bank` made player `p`'s current one (0x177c68).
    fn motion_set(&mut self, blend: f32, p: u32, bank: u32, index: i32) -> bool {
        if bank == 0 {
            return false;
        }
        self.ram.w32(p + 0x20, 0);
        let first = self.ram.r16(bank + 4) as i16 as i32;
        let count = self.ram.r16(bank + 6) as i16 as i32;
        if index < first || index >= first + count {
            return false;
        }
        let m = self.ram.r32(self.ram.r32(bank + 8) + 4 * (index - first) as u32);
        if m == 0 {
            return false;
        }
        self.ram.w32(p + 0x20, m);
        self.ram.wi32(p + 0x24, index);
        if blend == 0.0 {
            self.ram.w32(p + 0x18, self.ram.r32(m + 8));
        } else {
            self.ram.wf32(p + 0x18, blend);
        }
        if self.ram.r32(p) & 0x80 == 0 {
            self.motion_prepare(p);
        }
        self.ram.w32(p, self.ram.r32(p) & !2);
        self.motion_bind(p);
        true
    }

    /// A twist angle (degrees) made the game's: through its 16-bit angle and back (−180 .. 180).
    fn twist(&self, deg: f32) -> f32 {
        let a = (deg * self.ram.rf32(ANGLE)).round() as i32 as i16;
        a as f32 * 0.005_493_164
    }

    /// Every slot's channels made to blend from their values (0x1782f4, the program's function: with the motion's
    /// flag 0x20 the root's motion folded into the object, its part's matrix into the object's +0x38).
    fn motion_prepare(&mut self, p: u32) {
        self.f_1782f4(p);
    }

    /// The current motion's tracks bound to the slots' channels (0x177d3c).
    fn motion_bind(&mut self, p: u32) {
        let m = self.ram.r32(p + 0x20);
        if m == 0 {
            return;
        }
        let flags = self.ram.r32(p);
        let remap = self.ram.r32(p + if flags & 4 != 0 { 0x2c } else { 0x28 });
        let slots = self.ram.r32(p + 8);
        let count = self.ram.ri32(p + 0x30);
        let map = self.ram.r32(p + 0x34);
        let parts = self.ram.r32(p + 0xc);
        let remapped = |mm: &Self, i: i32| -> i32 {
            if remap == 0 || (mm.ram.r16(remap) as i16 as i32) <= i {
                i
            } else {
                mm.ram.r16(remap + 2 + 2 * i as u32) as i16 as i32
            }
        };
        let tracks = self.ram.r32(m + 4);
        for k in 0..self.ram.r16(m + 2) as i16 as u32 {
            let t = tracks + 0x20 * k;
            let slot = self.ram.r16(t + 4) as i16 as i32;
            if slot < 0 {
                continue;
            }
            let target = remapped(self, slot);
            if target < 0 || target >= count {
                continue;
            }
            let s = slots + 0xa0 * if flags & 0x400 != 0 { target as u32 } else { slot as u32 };
            if flags & 0x100 != 0 && self.ram.r32(s) & 0xff0000 & flags == 0 {
                continue;
            }
            let pk = self.ram.r16(map + 2 * target as u32) as i16;
            if pk < 0 {
                continue;
            }
            let part = parts + 0xb0 * pk as u32;
            self.ram.w32(s + 0xc, part);
            let kind = self.ram.r32(t);
            let (interp, size) = if kind & 0x0200_0000 != 0 { (LINEAR, 0x10) } else { (CUBIC, 0x50) };
            let mut ch = 0;
            for (bit, c) in [(1u32, 0u32), (2, 1), (0x1c, 2)] {
                if kind & bit != 0 {
                    ch = s + 0x10 + 0x30 * c;
                    if kind & 0x0600_0000 != 0 {
                        self.ram.w32(ch + 0x20, interp);
                        self.ram.w32(ch + 0x24, size);
                    }
                }
            }
            if ch == 0 {
                continue;
            }
            self.ram.w32(ch + 0xc, t);
            let f = self.ram.r32(ch);
            self.ram.w32(ch, f & !1);
            let sflags = self.ram.r32(s);
            if kind & 1 != 0 {
                self.ram.w32(ch + 0x28, part + 0x50);
                if f & 2 != 0 {
                    let mut v = v4(&self.ram, part + 0x50);
                    if flags & 4 != 0 {
                        for (b, k2) in [(0x100u32, 0usize), (0x200, 1), (0x400, 2)] {
                            if sflags & b != 0 {
                                v[k2] = -v[k2];
                                break;
                            }
                        }
                    }
                    if sflags & 0x2000 != 0 && v[0] > 0.0 {
                        v[0] /= self.ram.rf32(s + 4);
                    }
                    put_v4(&mut self.ram, ch + 0x10, v);
                }
            }
            if kind & 2 != 0 {
                self.ram.w32(ch + 0x28, part + 0x60);
                if f & 2 != 0 {
                    let v = v4(&self.ram, part + 0x60);
                    put_v4(&mut self.ram, ch + 0x10, v);
                }
            }
            if kind & 0x1c != 0 {
                self.ram.w32(ch + 0x28, part + 0x70);
                if f & 2 != 0 {
                    let mut v = v4(&self.ram, part + 0x70);
                    if flags & 4 != 0 {
                        for (b, k2) in [(0x10u32, 0usize), (0x20, 1), (0x40, 2)] {
                            if sflags & b != 0 {
                                v[k2] = -v[k2];
                                break;
                            }
                        }
                        if sflags & 0x80 != 0 {
                            v[3] = -v[3];
                        }
                    }
                    if sflags & 0x1000 != 0 {
                        v = v.map(|x| x * 2.0);
                        v[1] -= 1.0;
                    }
                    v[3] = self.twist(v[3]);
                    put_v4(&mut self.ram, ch + 0x10, v);
                }
            }
        }
        // the channels without a track this motion: back towards their part's present value
        for i in 0..count as u32 {
            let s = slots + 0xa0 * i;
            if self.ram.r32(s + 0xc) == 0 || (flags & 0x100 != 0 && self.ram.r32(s) & 0xff0000 & flags == 0) {
                continue;
            }
            let target = remapped(self, i as i32);
            if target < 0 || target >= count {
                continue;
            }
            let pk = self.ram.r16(map + 2 * target as u32) as i16;
            if pk < 0 {
                continue;
            }
            let part = parts + 0xb0 * pk as u32;
            for c in 0..3u32 {
                let ch = s + 0x10 + 0x30 * c;
                let f = self.ram.r32(ch);
                if f & 1 == 0 {
                    continue;
                }
                self.ram.w32(ch, f & !1);
                let dest = part + 0x50 + 0x10 * c;
                self.ram.w32(ch + 0x28, dest);
                let mut v = v4(&self.ram, dest);
                if c == 2 {
                    v[3] = self.twist(v[3]);
                }
                put_v4(&mut self.ram, ch + 0x10, v);
            }
        }
    }

    /// A track's value at `time` between its keys `k` and `k + 1` (the interpolators 0x179298 / 0x179320).
    fn interpolate(&self, ch: u32, track: u32, k: u32, time: f32) -> [f32; 4] {
        let times = self.ram.r32(track + 0x10);
        let values = self.ram.r32(track + 0x14);
        let (t0, t1) = (self.ram.rf32(times + 4 * k), self.ram.rf32(times + 4 * k + 4));
        let dt = t1 - t0;
        if self.ram.r32(ch + 0x20) == CUBIC {
            let key = values + 0x50 * k;
            if dt <= self.ram.rf32(GAP_CUBIC) {
                return v4(&self.ram, key + 0x50);
            }
            let t = (time - t0) / dt;
            let c = |o: u32| v4(&self.ram, key + o);
            let (a, b, cc, d) = (c(0x10), c(0x20), c(0x30), c(0x40));
            std::array::from_fn(|i| ((a[i] * t + b[i]) * t + cc[i]) * t + d[i])
        } else {
            let key = values + 0x10 * k;
            if dt <= self.ram.rf32(GAP_LINEAR) {
                return v4(&self.ram, key + 0x10);
            }
            let t = (time - t0) / dt;
            lerp(v4(&self.ram, key + 0x10), v4(&self.ram, key), t)
        }
    }

    /// A key's value (its first vector).
    fn key(&self, ch: u32, track: u32, k: u32) -> [f32; 4] {
        let stride = self.ram.r32(ch + 0x24);
        v4(&self.ram, self.ram.r32(track + 0x14) + stride * k)
    }

    /// A channel sampled at `time` (0x179400): blending (until `blend_end`, from the motion's `start`) from its value
    /// to the track, else the track's value; into its destination.
    fn sample(&mut self, ch: u32, time: f32, blend_end: f32, start: f32) {
        let track = self.ram.r32(ch + 0xc);
        let n = self.ram.r16(track + 6) as i16 as u32;
        if n == 0 {
            return;
        }
        let times = self.ram.r32(track + 0x10);
        let tk = |m: &Self, k: u32| m.ram.rf32(times + 4 * k);
        let dest = self.ram.r32(ch + 0x28);
        if self.ram.r32(ch) & 2 != 0 {
            if blend_end != 0.0 {
                let target = if blend_end >= tk(self, n - 1) {
                    self.key(ch, track, n - 1)
                } else if blend_end <= tk(self, 0) {
                    self.key(ch, track, 0)
                } else {
                    let mut v = self.key(ch, track, n - 1);
                    for k in 0..n - 1 {
                        if tk(self, k) == blend_end {
                            v = self.key(ch, track, k);
                            break;
                        }
                        if tk(self, k + 1) == blend_end {
                            v = self.key(ch, track, k + 1);
                            break;
                        }
                        if blend_end < tk(self, k + 1) {
                            v = self.interpolate(ch, track, k, blend_end);
                            break;
                        }
                    }
                    v
                };
                let t = (time - start) / (blend_end - start);
                let from = v4(&self.ram, ch + 0x10);
                put_v4(&mut self.ram, dest, lerp(target, from, t));
                return;
            }
            self.ram.w32(ch, self.ram.r32(ch) & !2);
            let now = v4(&self.ram, dest);
            put_v4(&mut self.ram, ch + 0x10, now);
        }
        let last = tk(self, n - 1);
        let value = if time >= last {
            self.key(ch, track, n - 1)
        } else if time <= tk(self, 0) {
            self.key(ch, track, 0)
        } else {
            // the key before `time`, searched from the cursor
            let mut k = self.ram.r32(ch + 4).min(n - 1);
            while k > 0 && tk(self, k) > time {
                k -= 1;
            }
            while k + 1 < n - 1 && tk(self, k + 1) <= time {
                k += 1;
            }
            self.ram.w32(ch + 4, k);
            if tk(self, k) == time {
                self.key(ch, track, k)
            } else if tk(self, k + 1) == time {
                self.key(ch, track, k + 1)
            } else {
                self.interpolate(ch, track, k, time)
            }
        };
        self.ram.wf32(ch + 8, time);
        put_v4(&mut self.ram, ch + 0x10, value);
        put_v4(&mut self.ram, dest, value);
    }

    /// A channel without a track blended back to its default (0x1797f0) until `blend_end`.
    fn settle(&mut self, ch: u32, c: u32, time: f32, blend_end: f32, start: f32) {
        let dest = self.ram.r32(ch + 0x28);
        let d = v4(&self.ram, CHANNEL_DEFAULTS + 0x10 * c);
        if blend_end != 0.0 && time < blend_end {
            let t = (time - start) / (blend_end - start);
            let from = v4(&self.ram, ch + 0x10);
            put_v4(&mut self.ram, dest, lerp(d, from, t));
            return;
        }
        put_v4(&mut self.ram, dest, d);
        put_v4(&mut self.ram, ch + 0x10, d);
        self.ram.w32(ch, self.ram.r32(ch) & !2);
    }

    /// Player `p`'s frame (0x178e3c): its time stepped (looped), every slot's channels sampled into their parts.
    pub fn motion_advance(&mut self, p: u32) -> u32 {
        let flags0 = self.ram.r32(p);
        let m = self.ram.r32(p + 0x20);
        if m == 0 || flags0 & 1 != 0 {
            return 0;
        }
        let duration = self.ram.rf32(m + 0xc);
        let mut time = self.ram.rf32(p + 0x10) + self.ram.rf32(p + 0x14);
        self.ram.wf32(p + 0x10, time);
        if self.ram.r32(p) & 2 != 0 {
            self.ram.w32(p, self.ram.r32(p) & !2);
            if flags0 & 8 != 0 {
                if duration <= time {
                    time -= duration;
                } else if time <= 0.0 {
                    time += duration;
                }
                self.ram.wf32(p + 0x10, time);
                self.ram.w32(p, self.ram.r32(p) | 0x40);
                self.motion_prepare(p);
                self.motion_bind(p);
            }
        }
        let mut blend_end = 0.0;
        if flags0 & 0x40 != 0 {
            let end = self.ram.rf32(p + 0x18);
            if end <= time {
                self.ram.w32(p, self.ram.r32(p) & !0x40);
            } else {
                blend_end = end;
            }
        }
        self.ram.w32(p, self.ram.r32(p) & !0x80);
        let start = self.ram.rf32(p + 0x1c);
        let slots = self.ram.r32(p + 8);
        for i in 0..self.ram.r32(p + 0x30) {
            let s = slots + 0xa0 * i;
            let part = self.ram.r32(s + 0xc);
            if part == 0 || self.ram.r32(part) & 8 != 0 || self.ram.r32(s) & 0x800 != 0 {
                continue;
            }
            if flags0 & 0x100 != 0 && self.ram.r32(s) & 0xff0000 & flags0 == 0 {
                continue;
            }
            for c in 0..3u32 {
                let ch = s + 0x10 + 0x30 * c;
                let track = self.ram.r32(ch + 0xc);
                if track == 0 {
                    if self.ram.r32(ch) & 2 != 0 {
                        self.settle(ch, c, time, blend_end, start);
                    }
                    continue;
                }
                let kind = self.ram.r32(track);
                self.sample(ch, time, blend_end, start);
                let sflags = self.ram.r32(s);
                if flags0 & 4 != 0 {
                    if kind & 1 != 0 {
                        for (b, k) in [(0x100u32, 0x50u32), (0x200, 0x54), (0x400, 0x58)] {
                            if sflags & b != 0 {
                                self.ram.wf32(part + k, -self.ram.rf32(part + k));
                                break;
                            }
                        }
                    }
                    if kind & 0x1c != 0 {
                        for (b, k) in [(0x10u32, 0x70u32), (0x20, 0x74), (0x40, 0x78)] {
                            if sflags & b != 0 {
                                self.ram.wf32(part + k, -self.ram.rf32(part + k));
                                break;
                            }
                        }
                        if sflags & 0x80 != 0 {
                            self.ram.wf32(part + 0x7c, -self.ram.rf32(part + 0x7c));
                        }
                    }
                }
                if sflags & 0x1000 != 0 && kind & 0x1c != 0 {
                    self.ram.wf32(part + 0x74, self.ram.rf32(part + 0x74) + 1.0);
                    let v = v4(&self.ram, part + 0x70).map(|x| x * 0.5);
                    put_v4(&mut self.ram, part + 0x70, v);
                }
                if sflags & 0x2000 != 0 && kind & 1 != 0 && self.ram.rf32(part + 0x50) > 0.0 {
                    self.ram.wf32(part + 0x50, self.ram.rf32(part + 0x50) * self.ram.rf32(s + 4));
                }
                if sflags & 1 != 0 && kind & 0x1c != 0 {
                    self.ram.wf32(part + 0x70, 0.0);
                    self.ram.wf32(part + 0x74, 1.0);
                    self.ram.wf32(part + 0x78, 0.0);
                }
            }
        }
        let next = self.ram.rf32(p + 0x10) + self.ram.rf32(p + 0x14);
        if next < duration && next > 0.0 {
            return m;
        }
        let f = self.ram.r32(p) | 2;
        self.ram.w32(p, f);
        f
    }
}
