//! The traces' named fields (doa2core re/ctrace.py, re/ftrace.py) into commands::Side / Fight.
#![allow(clippy::unwrap_used, clippy::panic, dead_code)]

use kumite_game::dead_or_alive::doa2;
use kumite_game::dead_or_alive::doa2::camera::{Camera, Last, Rec, Scalar, Track, View};
use kumite_game::dead_or_alive::doa2::commands::{Fight, Input, Ring, Side, Was};
use kumite_game::dead_or_alive::doa2::mot::{Curve, Limb, Play, Pose};
use kumite_game::dead_or_alive::doa2::script::{At, Trail};
use kumite_game::dead_or_alive::doa2::skeleton::{self, Limb as Ik};
use kumite_game::dead_or_alive::doa2::vmath::Mat;
use serde_json::Value;

/// An entry's "out" as re/compact.py stores it (only what changed, `{index: value}`, nested) put back on its input.
pub fn patched(base: &Value, patch: &Value) -> Value {
    let Value::Object(p) = patch else { return patch.clone() };
    let mut v = base.clone();
    for (k, x) in p {
        let at = match &mut v {
            Value::Array(a) => k.parse::<usize>().ok().and_then(|i| a.get_mut(i)),
            Value::Object(o) => o.get_mut(k),
            _ => None,
        };
        let at = at.unwrap_or_else(|| panic!("patch {k} has no place"));
        *at = patched(at, x);
    }
    v
}

/// A ring as the traces list it: 16 x (frames, held, new, mash), then the newest index.
pub fn ring(v: &Value) -> Ring {
    let r: Vec<u16> = v.as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u16).collect();
    let mut ring = Ring { newest: r[64] as u8, ..Ring::default() };
    for (e, v) in ring.at.iter_mut().zip(r.chunks(4)) {
        *e = Input { frames: v[0], held: v[1], new: v[2], mash: v[3] };
    }
    ring
}

pub fn side(names: &[String], v: &[Value], ring: Ring) -> Side {
    let mut s = Side { ring, ..Side::default() };
    for (k, x) in names.iter().zip(v) {
        let n = x.as_i64().unwrap();
        match k.as_str() {
            "chr" => s.chr = n as u8,
            "b2" => s.b2 = n as u8,
            "health" => s.health = n as u16,
            "b26" => s.b26 = n as u16,
            "gd40" => s.gd40 = n as u16,
            "fb90" => s.fb90 = n as u8,
            "b0" => s.b0 = n as u8,
            "b59" => s.b59 = n as u8,
            "gdc8" => s.gdc8 = n as u16,
            "gdb0" => s.gdb0 = n as u16,
            "gd00" => s.gd00 = n as u16,
            "gd08" => s.gd08 = n as u16,
            "gd10" => s.gd10 = n as u16,
            "gd18" => s.gd18 = n as u16,
            "gd38" => s.gd38 = n as u8,
            "gd50" => s.gd50 = n as u16,
            "gd58" => s.gd58 = n as u8,
            "gd60" => s.gd60 = n as u8,
            "gd68" => s.gd68 = n as u8,
            "gb98" => s.gb98 = n as u32,
            "g70" => s.g70 = n as u16,
            "fac0" => s.fac0 = n as u16,
            "gcb0" => s.gcb0 = n as u8,
            "gcf8" => s.gcf8 = n as u16,
            "held" => s.held = n as u16,
            "before" => s.before = n as u16,
            "pressed" => s.pressed = n as u16,
            "mash" => s.mash = n as u16,
            "action" => s.action = n as u16,
            "next" => s.next = n as u16,
            "b32" => s.b32 = n as u8,
            "state" => s.state = n as u8,
            "b34" => s.b34 = n as u8,
            "b35" => s.b35 = n as u8,
            "b37" => s.b37 = n as u8,
            "b39" => s.b39 = n as u8,
            "b3a" => s.b3a = n as i8,
            "b3b" => s.b3b = n as u8,
            "b41" => s.b41 = n as u8,
            "b42" => s.b42 = n as u8,
            "b44" => s.b44 = n as u8,
            "b48" => s.b48 = n as u8,
            "b4a" => s.b4a = n as u8,
            "b4b" => s.b4b = n as u8,
            "b50" => s.b50 = n as u16,
            "b5a" => s.b5a = n as u8,
            "b5b" => s.b5b = n as u8,
            "b62" => s.b62 = n as u8,
            "f10" => s.f10 = f32::from_bits(n as u32),
            "facing" => s.facing = n as u8,
            "gbd0" => s.gbd0 = n as u32,
            "gd8" => s.gd8 = n as u16,
            "gbe0" => s.gbe0 = n as u32,
            "gf8" => s.gf8 = n as i32,
            "gc00" => s.gc00 = n as i32,
            "gc10" => s.gc10 = n as i32,
            "gc38" => s.gc38 = n as u8,
            "gc40" => s.gc40 = n as u8,
            "g48" => s.g48 = n as u16,
            "g50" => s.g50 = n as u16,
            "gc58" => s.gc58 = n as u8,
            "gc60" => s.gc60 = n as u8,
            "gc68" => s.gc68 = n as u8,
            "g78" => s.g78 = n as u16,
            "g80" => s.g80 = n as u16,
            "g90" => s.g90 = n as i16,
            "g98" => s.g98 = n as i16,
            "ga0" => s.ga0 = n as u8,
            "gcb8" => s.gcb8 = n as i16,
            "gcc0" => s.gcc0 = n as i16,
            "gcc8" => s.gcc8 = n as u8,
            "gcd0" => s.gcd0 = n as u8,
            "count" => s.count = n as i8,
            "gd30" => s.gd30 = n as u8,
            "gd48" => s.gd48 = n as u16,
            "gd70" => s.gd70 = n as u8,
            "gd78" => s.gd78 = n as u8,
            "gd80" => s.gd80 = n as i16,
            "gd98" => s.gd98 = n as i16,
            "gda0" => s.gda0 = n as u8,
            "gdd0" => s.gdd0 = f32::from_bits(n as u32),
            "x2e78" => s.x2e78 = n as u8,
            "fc00" => s.fc00 = n as u8,
            "f9a2" => s.f9a2 = n as u8,
            "e3a8" => s.e3a8 = n as u8,
            "e248" => s.e248 = n as u8,
            q if q.starts_with("queue") => s.queue[usize::from(q.as_bytes()[5] - b'0')] = n as u16,
            other => panic!("field {other}"),
        }
    }
    s
}

pub fn fight(names: &[String], v: &[Value], sides: [Side; 2]) -> Fight {
    let mut f = Fight { sides, ..Fight::default() };
    for (k, x) in names.iter().zip(v) {
        let n = x.as_i64().unwrap();
        match k.as_str() {
            "c84" => f.c84 = n as u8,
            "mode" => f.mode = n as u8,
            "c8a" => f.c8a = n as u8,
            "d91" => f.d91 = n as u8,
            "d92" => f.d92 = n as u8,
            "e45a" => f.e45a = n as u8,
            "e452" => f.e452 = n as u8,
            "e4e1" => f.e4e1 = n as u8,
            "dbe8" => f.dbe8 = n as i32,
            "dbec" => f.dbec = n as i32,
            "dbf0" => f.dbf0 = n as i32,
            "dbf4" => f.dbf4 = n as i32,
            "action" => f.action = n as u16,
            "x5b1a10" => f.x5b1a10 = n as u8,
            "ef60" => f.ef60 = n as u8,
            "db90" => f.db90 = n as u32,
            "dd7c" => f.dd7c = n as u16,
            "e460" => f.e460 = n as u16,
            e if e.starts_with("e51") => f.e51[usize::from_str_radix(&e[3..], 16).unwrap() / 2] = n as u16,
            "e4dc" => f.e4dc = n as u8,
            "dd54" => f.dd54 = n as u8,
            "dd4c" => f.dd4c = n as u8,
            "e4e4" => f.e4e4 = n as u8,
            "e2e2" => f.e2e2 = n as u8,
            "e4cc" => f.e4cc = n as u8,
            "e520" => f.e520 = n as u8,
            "dce8" => f.dce8 = n as u32,
            "dbb0" => f.dbb0 = n as u8,
            "db88" => f.db88 = n as u8,
            "e34d" => f.e34d = n as u8,
            "e358" => f.e358 = n as u8,
            "ed7d" => f.ed7d = n as u8,
            "dda2" => f.dda2 = n as i16,
            "dda4" => f.dda4 = n as u16,
            "dd7a" => f.dd7a = n as i8,
            "dd7b" => f.dd7b = n as i8,
            "ee28" => f.ee28 = n as i32,
            other => panic!("field {other}"),
        }
    }
    f
}

/// The RAM a unit trace (doa2core re/utrace.py) holds: its ranges, each unit's input (the first whole, then runs
/// against the one before) and its output (runs against its input).
pub struct Ram(pub std::collections::BTreeMap<u32, u8>);

thread_local! {
    /// Some: the addresses read are put in (tests/frame.rs keeps only those in its fixtures).
    pub static READS: std::cell::RefCell<Option<std::collections::BTreeSet<u32>>> = const { std::cell::RefCell::new(None) };
}

impl Ram {
    /// Puts `[addr, hex]` runs (or a `{addr: hex}` whole dump) on this RAM.
    pub fn put(&mut self, v: &Value) {
        let mut put = |a: &str, h: &str| {
            let a = u32::from_str_radix(a, 16).unwrap();
            for (i, b) in (0..h.len()).step_by(2).enumerate() {
                self.0.insert(a + i as u32, u8::from_str_radix(&h[b..b + 2], 16).unwrap());
            }
        };
        match v {
            Value::Object(m) => m.iter().for_each(|(a, h)| put(a, h.as_str().unwrap())),
            Value::Array(runs) => runs.iter().for_each(|r| put(r[0].as_str().unwrap(), r[1].as_str().unwrap())),
            _ => panic!("ram {v}"),
        }
    }
    pub fn u8(&self, a: u32) -> u8 {
        READS.with(|r| r.borrow_mut().as_mut().map(|s| s.insert(a)));
        self.0.get(&a).copied().unwrap_or(0)
    }
    pub fn u16(&self, a: u32) -> u16 {
        u16::from_le_bytes([self.u8(a), self.u8(a + 1)])
    }
    pub fn u32(&self, a: u32) -> u32 {
        u32::from_le_bytes([self.u8(a), self.u8(a + 1), self.u8(a + 2), self.u8(a + 3)])
    }

    /// The fight as commands::Fight names it (the fields the state machines and the move start use; others 0).
    pub fn fight(&self) -> Fight {
        let mut f = Fight::default();
        for p in 0..2u32 {
            // the CPU records, their pointers (the script +0xC / +0x10, the lists +0x78..) into the side's bin (by its slot +0x61, 0x2AEB90) as bin offsets
            let at = 0x3B8288 + 0xF8 * p;
            let base = [0xB4_0000, 0xEA_8000, 0x121_8000, 0x157_8000][usize::from(self.u8(0x48C371 + 0x68 * p).min(3))];
            let r = &mut f.cpu[p as usize].0;
            for (i, b) in r.iter_mut().enumerate() {
                *b = self.u8(at + i as u32);
            }
            for o in [0xC, 0x10].into_iter().chain((0x78..0x98).step_by(4)) {
                let v = self.u32(at + o as u32);
                if (base..base + 0x10_0000).contains(&v) {
                    r[o..o + 4].copy_from_slice(&(v - base).to_le_bytes());
                }
            }
        }
        (f.dce8, f.dbb0, f.dcf4, f.ddcc, f.ddcd, f.e520) = (self.u32(0x64DCE8), self.u8(0x64DBB0), self.u8(0x64DCF4), self.u8(0x64DDCC), self.u8(0x64DDCD), self.u8(0x64E520));
        f.db88 = self.u8(0x64DB88);
        (f.e340, f.dbb8) = ([self.u8(0x64E340), self.u8(0x64E341)], [self.u8(0x64DBB8), self.u8(0x64DBB9)]);
        for p in 0..2u32 {
            let b = 0x48C310 + 0x68 * p;
            let (h, w) = (|o: u32| self.u16(o + 2 * p), |o: u32| self.u8(o + p));
            let s = &mut f.sides[p as usize];
            let r = 0x3B8478 + 0x82 * p;
            s.ring.newest = self.u8(r + 0x80);
            for (i, e) in s.ring.at.iter_mut().enumerate() {
                let e0 = r + 8 * i as u32;
                *e = Input { frames: self.u16(e0), held: self.u16(e0 + 2), new: self.u16(e0 + 4), mash: self.u16(e0 + 6) };
            }
            (s.b0, s.chr, s.b2, s.b3, s.f10) = (self.u8(b), self.u8(b + 1), self.u8(b + 2), self.u8(b + 3), f32::from_bits(self.u32(b + 0x10)));
            (s.b14, s.b1c, s.health, s.b22, s.b26, s.b2c) = (self.u32(b + 0x14), self.u32(b + 0x1C), self.u16(b + 0x20), self.u16(b + 0x22), self.u16(b + 0x26), self.u16(b + 0x2C));
            (s.action, s.next, s.b32, s.state, s.b34, s.b35, s.b37) =
                (self.u16(b + 0x2E), self.u16(b + 0x30), self.u8(b + 0x32), self.u8(b + 0x33), self.u8(b + 0x34), self.u8(b + 0x35), self.u8(b + 0x37));
            (s.b39, s.b3a, s.b3b, s.b3c, s.b3f, s.b41, s.b42, s.b43, s.b44) =
                (self.u8(b + 0x39), self.u8(b + 0x3A) as i8, self.u8(b + 0x3B), self.u8(b + 0x3C), self.u8(b + 0x3F), self.u8(b + 0x41), self.u8(b + 0x42), self.u8(b + 0x43), self.u8(b + 0x44));
            (s.b45, s.b46, s.b48, s.b4a, s.b4b, s.b4e, s.b50) = (self.u8(b + 0x45), self.u8(b + 0x46), self.u8(b + 0x48), self.u8(b + 0x4A), self.u8(b + 0x4B), self.u16(b + 0x4E), self.u16(b + 0x50));
            (s.b52, s.b54, s.b59, s.b5a, s.b5b, s.b60, s.b61, s.b62) =
                (self.u8(b + 0x52), self.u8(b + 0x54), self.u8(b + 0x59), self.u8(b + 0x5A), self.u8(b + 0x5B), self.u8(b + 0x60), self.u8(b + 0x61), self.u8(b + 0x62));
            for (was, at) in [(&mut s.was, 0x5AE4D0), (&mut s.was2, 0x5AE5A0)] {
                let c = at + 0x68 * p;
                *was = Was {
                    b34: self.u8(c + 0x34),
                    b3b: self.u8(c + 0x3B),
                    b46: self.u8(c + 0x46),
                    b4b: self.u8(c + 0x4B),
                    state: self.u8(c + 0x33),
                    action: self.u16(c + 0x2E),
                    b14: self.u32(c + 0x14),
                    b1c: self.u32(c + 0x1C),
                    b2c: self.u16(c + 0x2C),
                    b64: self.u8(c + 0x64),
                };
            }
            (s.fa80, s.faa8, s.fac0, s.fac8, s.fb30, s.fb38, s.fb40, s.fd00) = (h(0x64FA80), h(0x64FAA8), h(0x64FAC0), h(0x64FAC8), h(0x64FB30), h(0x64FB38), h(0x64FB40), h(0x64FD00));
            (s.fae0, s.fae8, s.fb08, s.fb18, s.fb28, s.fb48, s.fb58, s.fb68, s.fb78) =
                (w(0x64FAE0), w(0x64FAE8), w(0x64FB08), w(0x64FB18), w(0x64FB28) as i8, w(0x64FB48), w(0x64FB58), w(0x64FB68), w(0x64FB78));
            (s.fba0, s.fba8, s.fbb0, s.fbb8, s.fbf0, s.fbf8, s.fc00, s.fc10, s.fc98, s.fca0, s.fcf0) =
                (w(0x64FBA0), w(0x64FBA8), w(0x64FBB0), w(0x64FBB8), w(0x64FBF0), self.u8(0x64FBF8 + p), w(0x64FC00), w(0x64FC10), w(0x64FC98), w(0x64FCA0), w(0x64FCF0));
            (s.x2e70, s.x2e78, s.x2e80, s.x2ea0, s.x2eb8, s.e310) = (w(0x652E70), w(0x652E78), w(0x652E80), w(0x652EA0), w(0x652EB8), w(0x64E310));
            s.gb98 = self.u32(0x64DB98 + 4 * p);
            s.gdd8 = self.u32(0x64DDD8 + 4 * p);
            let fl = |a: u32| [0, 4, 8].map(|o| f32::from_bits(self.u32(a + o)));
            (s.b18, s.b38, s.b58, s.pos, s.x770) = (self.u32(b + 0x18), self.u8(b + 0x38), self.u8(b + 0x58), fl(b + 4), fl(0x5AE770 + 16 * p));
            s.f9a2 = self.u8(0x48F9A2 + p);
            (s.b3d, s.b5f, s.b64, s.x2ec0, s.fa98, s.faa0, s.fcc8) = (self.u8(b + 0x3D), self.u8(b + 0x5F), self.u8(b + 0x64), w(0x652EC0), h(0x64FA98), h(0x64FAA0), w(0x64FCC8));
            (s.fc60, s.fc68, s.fb60, s.fb61, s.fcd8, s.fce0) = (w(0x64FC60), h(0x64FC68), self.u8(0x64FB60 + 2 * p), self.u8(0x64FB61 + 2 * p), h(0x64FCD8), h(0x64FCE0));
            s.fce8 = h(0x64FCE8);
            (s.b3e, s.b47, s.e448, s.e450) = (self.u8(b + 0x3E), self.u8(b + 0x47), w(0x64E448), w(0x64E450));
            (s.b40, s.b5d, s.x2ea8, s.faf0) = (self.u8(b + 0x40), self.u8(b + 0x5D), w(0x652EA8), w(0x64FAF0));
            (s.fa90, s.fbd0) = (self.u32(0x64FA90 + 4 * p), self.u8(0x64FBD0 + 2 * p));
            (s.fad0, s.fb70, s.fbe0, s.fc40, s.fc50, s.fc58, s.fc90) = (w(0x64FAD0), w(0x64FB70), w(0x64FBE0), w(0x64FC40), w(0x64FC50), w(0x64FC58), w(0x64FC90));
            (s.x2e88, s.x2e90, s.x2e98) = (w(0x652E88), w(0x652E90), w(0x652E98));
            let half = u32::from(s.b61 & 0xFE) ^ 2;
            (s.e350, s.x12d0) = (self.u16(0x64E350 + 4 * p + half), self.u16(0x4912D0 + 10 * p + half) as i16);
            let r = 0x4FADC8 + 0x30 * p;
            (s.h00, s.h16, s.h24, s.h28, s.h29, s.h2a, s.h2c) =
                (self.u8(r), self.u16(r + 0x16), f32::from_bits(self.u32(r + 0x24)), self.u8(r + 0x28), self.u8(r + 0x29), self.u8(r + 0x2A), self.u8(r + 0x2C));
            s.fcf8 = w(0x64FCF8);
            (s.fc08, s.fb00, s.fb98, s.x2ec8, s.x2ed0, s.x2ed8, s.x2ee0) = (w(0x64FC08), w(0x64FB00), w(0x64FB98), w(0x652EC8), w(0x652ED0), h(0x652ED8), h(0x652EE0));
            s.place = [0, 0x10].map(|o| fl(0x531B80 + 0x20 * p + o));
            (s.b4c, s.b5e, s.fbd8, s.f490, s.fab0, s.fab8, s.faf8, s.x2eb0) =
                (self.u8(b + 0x4C), self.u8(b + 0x5E), w(0x64FBD8), f32::from_bits(self.u32(0x64F490 + 4 * p)), w(0x64FAB0), h(0x64FAB8), f32::from_bits(self.u32(0x64FAF8 + 4 * p)), w(0x652EB0));
            (s.b53, s.kept, s.moved, s.f468) = (self.u8(b + 0x53), fl(0x531C30 + 16 * p), [0, 4].map(|o| f32::from_bits(self.u32(0x531C20 + 8 * p + o))), self.u32(0x64F468 + 4 * p));
            (s.f0e8, s.f0f0, s.fbc8, s.fc88, s.fc28) = (self.u32(0x64F0E8 + 4 * p), self.u32(0x64F0F0 + 4 * p), w(0x64FBC8), self.u32(0x64FC88 + 4 * p) as i32, w(0x64FC28));
            (s.fb80, s.fb88, s.fc18, s.x750, s.x1c00) = (w(0x64FB80), w(0x64FB88), self.u32(0x64FC18 + 4 * p), fl(0x5AE750 + 16 * p), fl(0x531C00 + 16 * p));
            (s.fc20, s.fc38) = (f32::from_bits(self.u32(0x64FC20 + 4 * p)), self.u32(0x64FC38 + 4 * p) as i32);
            (s.fc30, s.fc48) = (self.u32(0x64FC30 + 4 * p), self.u32(0x64FC48 + 4 * p));
            (s.fbe8, s.fc78, s.fcd0) = (w(0x64FBE8), w(0x64FC78), w(0x64FCD0));
            (s.fb20, s.fb50, s.fca8, s.fcc0) = (w(0x64FB20), self.u32(0x64FB50 + 4 * p), w(0x64FCA8), w(0x64FCC0));
            let l = |a: u32| self.u32(a + 4 * p);
            let lf = |a: u32| f32::from_bits(self.u32(a + 4 * p));
            (s.vel, s.flown) = ([lf(0x64F440), lf(0x64F448), lf(0x64F450)], [0, 4, 8].map(|o| f32::from_bits(self.u32(0x531C50 + 16 * p + o))));
            (s.f4a0, s.x2e28, s.f4b0, s.f4b8, s.f4c0, s.f4c8, s.f4d0) = (self.u32(0x64F4A0 + 4 * p), self.u32(0x652E28 + 4 * p), lf(0x64F4B0), lf(0x64F4B8), lf(0x64F4C0), lf(0x64F4C8), lf(0x64F4D0));
            s.voice = (self.u8(0x667DEE + 12 * p) != 0).then(|| self.u16(0x667DEC + 12 * p));
            s.voice_age = self.u32(0x667DF0 + 12 * p);
            (s.face, s.idle) = (self.u32(0x667CA0 + 0x78 * p), self.u32(0x652D88 + 4 * p) as i32);
            (s.face_c, s.face_e, s.face_1a) = (self.u8(0x667C8C + 0x78 * p), self.u16(0x667C8E + 0x78 * p) as i16, self.u16(0x667C9A + 0x78 * p) != 0);
            (s.f4d8, s.f4e0, s.f4e8, s.f4f0, s.f4f8) = (l(0x64F4D8), f32::from_bits(l(0x64F4E0)), l(0x64F4E8), l(0x64F4F0), w(0x64F4F8));
            (s.b24, s.b28, s.b2a, s.fd68, s.e4e8, s.e5b0) = (self.u16(b + 0x24), self.u16(b + 0x28), self.u16(b + 0x2A), w(0x64FD68), h(0x64E4E8), w(0x64E5B0));
            s.e5b3 = w(0x64E5B3);
            (s.fd78, s.fd80, s.fd88, s.fd90) = (l(0x64FD78), l(0x64FD80), l(0x64FD88), l(0x64FD90));
            (s.fd58, s.fd60) = (self.u16(0x64FD58 + 2 * p), w(0x64FD60));
            let g = 0x668FC0 + 0x3C * p;
            (s.tg36, s.tg38, s.tg39, s.tg_move, s.tg_e4e1) = (self.u16(g + 0x36), self.u8(g + 0x38), self.u8(g + 0x39), self.u16(0x652DB0 + 2 * p), w(0x652DB8));
            let c = 0x5AE670 + 0x68 * p;
            s.hit = doa2::commands::Hit {
                b14: self.u32(c + 0x14),
                action: self.u16(c + 0x2E),
                next: self.u16(c + 0x30),
                b32: self.u8(c + 0x32),
                state: self.u8(c + 0x33),
                b36: self.u8(c + 0x36),
                b3a: self.u8(c + 0x3A) as i8,
                b3c: self.u8(c + 0x3C),
                b45: self.u8(c + 0x45),
                b46: self.u8(c + 0x46),
                b4b: self.u8(c + 0x4B),
            };
        }
        (f.fa70, f.x2eb2, f.e4d5, f.e5a9, f.ef5c, f.rng) = (self.u16(0x64FA70), self.u8(0x652EB2), self.u8(0x64E4D5), self.u8(0x64E5A9), self.u32(0x64EF5C), self.u32(0x64F9E8));
        (f.e45c, f.fd08, f.e460) = (f32::from_bits(self.u32(0x64E45C)), f32::from_bits(self.u32(0x64FD08)), self.u16(0x64E460));
        for (i, e) in f.e51.iter_mut().enumerate() {
            *e = self.u16(0x64E510 + 2 * i as u32);
        }
        (f.fca2, f.fc80) = (self.u8(0x64FCA2), self.u32(0x64FC80));
        let fl = |a: u32| f32::from_bits(self.u32(a));
        (f.e314, f.f508, f.f500, f.f0e2) = (fl(0x64E314), fl(0x64F508), [fl(0x64F500), fl(0x64F504)], self.u8(0x64F0E2) as i8);
        (f.fbca, f.fbea, f.x740) = (self.u8(0x64FBCA) as i8, self.u8(0x64FBEA) as i8, [fl(0x5AE740), fl(0x5AE744), fl(0x5AE748)]);
        let b = |a: u32| self.u8(a);
        for (i, e) in f.effects.iter_mut().enumerate() {
            let a = 0x487EC0 + 0x30 * i as u32;
            let parts = std::array::from_fn(|k| std::array::from_fn(|j| b(self.u32(a + 4) + 0x50 * k as u32 + j as u32)));
            *e = doa2::commands::Effect { on: b(a), frames: self.u16(a + 0x28), kind: b(a + 0x2C), start: b(a + 0x2D), parts };
        }
        (f.fd50, f.e456, f.e453, f.e454, f.fd63, f.fdab, f.fd70) = (b(0x64FD50), b(0x64E456), b(0x64E453), b(0x64E454), b(0x64FD63), b(0x64FDAB), self.u32(0x64FD70));
        (f.e4ec, f.fd62, f.e4ed, f.fd53, f.e5a6) = (b(0x64E4EC), b(0x64FD62), b(0x64E4ED), b(0x64FD53), b(0x64E5A6));
        (f.e4db, f.e4f3, f.e4e5, f.e4ef) = (b(0x64E4DB), b(0x64E4F3), b(0x64E4E5), b(0x64E4EF));
        (f.ed14, f.e4cd, f.e4d6) = (self.u32(0x64ED14), b(0x64E4CD), b(0x64E4D6));
        (f.e4d7, f.e36b, f.e524, f.e522, f.e4e3) = (b(0x64E4D7), b(0x64E36B), b(0x64E524), b(0x64E522), b(0x64E4E3));
        f.ecc8 = self.u32(0x64ECC8) as i32;
        (f.ed78, f.ed84, f.ed5c, f.ed5d, f.ed54, f.ed58) = (self.u32(0x64ED78) as i32, self.u16(0x64ED84), b(0x64ED5C), b(0x64ED5D), self.u32(0x64ED54), self.u32(0x64ED58));
        f.ed64 = f32::from_bits(self.u32(0x64ED64));
        (f.e45a, f.e4e0, f.fd05, f.x2eb3, f.fbba, f.efb6) = (self.u8(0x64E45A), self.u8(0x64E4E0), self.u8(0x64FD05), self.u8(0x652EB3), self.u8(0x64FBBA), self.u8(0x64EFB6));
        (f.e2e0, f.e32d) = (self.u8(0x64E2E0 + u32::from(self.u8(0x64E34E))), self.u8(0x64E32D));
        (f.e336, f.x2b40, f.e543, f.e4ce, f.e455) = (self.u8(0x64E336), self.u8(0x652B40), self.u8(0x64E543), self.u8(0x64E4CE), self.u8(0x64E455));
        if f.ed14 == 0 && self.u32(0x664740) == 0x270258 {
            // scene 0's wait (0x270138: the yield's saved ra and s1)
            f.start = (1, self.u32(0x664760));
        } else if f.ed14 == 0 && self.u8(0x64E308) != 0 {
            // the match's intro 0x26FAD8 (its yields' saved ra and s7)
            let s7 = self.u32(0x664750);
            f.start = match self.u32(0x6646D0) {
                0x26FE28 => (2, 0),
                0x26FE40 => (3, s7),
                0x26FEE4 => (4, 0),
                0x26FEF8 => (5, s7),
                _ => (0, 0),
            };
        }
        (f.e4cc, f.fd04, f.fd06) = (self.u8(0x64E4CC), self.u8(0x64FD04), self.u8(0x64FD06));
        (f.e4e1, f.e2e2, f.e34d, f.e358, f.ef60, f.db90) = (self.u8(0x64E4E1), self.u8(0x64E2E2), self.u8(0x64E34D), self.u8(0x64E358), self.u8(0x64EF60), self.u32(0x64DB90));
        if f.ed14 == 4 && f.e4e1 == 4 {
            // the scene thread's return address and s6 its yield saved (0x20044C)
            f.win = match self.u32(0x664630) {
                // 0x26E298's waits (its frame 0xA0 deeper; s2 its countdown)
                0x26E428 => (4, self.u32(0x664660)),
                0x26E608 => (5, 0),
                0x26E6C0 => (6, 0),
                // (inside the menu's 0x25B8D8, called from 0x26E808)
                _ if self.u32(0x664700) == 0x26E810 => (7, 0),
                _ => (
                    match self.u32(0x6646D0) {
                        0x2695D0 => 1,
                        0x269A38 => 2,
                        _ => 3,
                    },
                    self.u32(0x664740),
                ),
            };
        }
        self.input(&mut f);
        f
    }

    /// The input code's fields (re/ctrace.py's and re/ftrace.py's names) on `f`.
    fn input(&self, f: &mut Fight) {
        for p in 0..2u32 {
            let (b, h, w) = (|a: u32| self.u8(a + p), |a: u32| self.u16(a + 2 * p), |a: u32| self.u32(a + 4 * p));
            let s = &mut f.sides[p as usize];
            (s.facing, s.gbd0, s.gd8, s.gbe0, s.gf8, s.gc00, s.gc10) = (b(0x64DCA8), w(0x64DBD0), h(0x64DBD8), w(0x64DBE0), w(0x64DBF8) as i32, w(0x64DC00) as i32, w(0x64DC10) as i32);
            (s.gc38, s.gc40, s.g48, s.g50, s.gc58, s.gc60, s.gc68, s.g78, s.g80) =
                (b(0x64DC38), b(0x64DC40), h(0x64DC48), h(0x64DC50), b(0x64DC58), b(0x64DC60), b(0x64DC68), h(0x64DC78), h(0x64DC80));
            (s.g90, s.g98, s.ga0, s.gcb8, s.gcc0, s.gcc8, s.gcd0, s.count) =
                (h(0x64DC90) as i16, h(0x64DC98) as i16, b(0x64DCA0), h(0x64DCB8) as i16, h(0x64DCC0) as i16, b(0x64DCC8), b(0x64DCD0), b(0x64DCD8) as i8);
            (s.gd30, s.gd48, s.gd70, s.gd78, s.gd80, s.gd98, s.gda0, s.gdd0) =
                (b(0x64DD30), h(0x64DD48), b(0x64DD70), b(0x64DD78), h(0x64DD80) as i16, h(0x64DD98) as i16, b(0x64DDA0), f32::from_bits(w(0x64DDD0)));
            (s.gd40, s.fb90, s.gdc8, s.gdb0, s.gd00, s.gd08, s.gd10, s.gd18) = (h(0x64DD40), b(0x64FB90), h(0x64DDC8), h(0x64DDB0), h(0x64DD00), h(0x64DD08), h(0x64DD10), h(0x64DD18));
            (s.gd38, s.gd50, s.gd58, s.gd60, s.gd68, s.g70, s.gcb0, s.gcf8) = (b(0x64DD38), h(0x64DD50), b(0x64DD58), b(0x64DD60), b(0x64DD68), h(0x64DC70), b(0x64DCB0), h(0x64DCF8));
            (s.held, s.before, s.pressed, s.mash) = (h(0x64E410), h(0x64E418), h(0x64E400), h(0x64E420));
            s.e3a8 = self.u8(0x64E3A8 + (p & 1));
            s.e248 = if s.b61 < 4 { self.u8(0x64E248 + u32::from(s.b61)) } else { 0 };
            s.queue = std::array::from_fn(|i| self.u16(0x3B8278 + 8 * p + 2 * i as u32));
        }
        (f.c84, f.mode, f.c8a, f.d91, f.d92, f.e452) = (self.u8(0x64DC84), self.u8(0x64E54D), self.u8(0x64DC8A), self.u8(0x64DD91), self.u8(0x64DD92), self.u8(0x64E452));
        (f.dbe8, f.dbec, f.dbf0, f.dbf4, f.action, f.x5b1a10) =
            (self.u32(0x64DBE8) as i32, self.u32(0x64DBEC) as i32, self.u32(0x64DBF0) as i32, self.u32(0x64DBF4) as i32, self.u16(0x64DC28), self.u8(0x5B1A10));
        (f.dd7c, f.e4dc, f.dd54, f.dd4c, f.e4e4, f.ed7d) = (self.u16(0x64DD7C), self.u8(0x64E4DC), self.u8(0x64DD54), self.u8(0x64DD4C), self.u8(0x64E4E4), self.u8(0x64ED7D));
        (f.dda2, f.dda4, f.dd7a, f.dd7b, f.ee28) = (self.u16(0x64DDA2) as i16, self.u16(0x64DDA4), self.u8(0x64DD7A) as i8, self.u8(0x64DD7B) as i8, self.u32(0x64EE28) as i32);
        f.db8c = self.u32(0x64DB8C);
    }
}

/// The script tables of this trace's bins ((the player whose bin, or 2: common), address): the players' at their
/// bin + 0x54 (player 0's bin in slot 0 at 0xB40000, player 1's in slot 1 at 0xEA8000), bin/anime_cm.bin's at 0xB30008.
pub fn tables(r: &Ram) -> [(u8, u32); 3] {
    // (unit traces without the bins' heads: Kasumi's and Ayane's, as in ee/vs.bin)
    let at = |a: u32, kasumi_ayane: u32| Some(r.u32(a)).filter(|&t| t != 0).unwrap_or(kasumi_ayane);
    [(0, at(0xB4_0054, 0xB4_6AC8)), (1, at(0xEA_8054, 0xEA_EF88)), (2, 0xB3_0008)]
}

/// Move `a` as [`at`] decodes its script pointer: the first move of its table whose script starts where its own does
/// (the tables alias moves: common 0x65..0x67 one script).
pub fn first_alias(r: &Ram, a: At) -> At {
    let Some(&(_, t)) = tables(r).iter().find(|(b, _)| *b == a.bin) else { return a };
    let s = r.u32(t + 4 * u32::from(a.id));
    (0..a.id).find(|&i| r.u32(t + 4 * u32::from(i)) == s).map_or(a, |id| At { id, ..a })
}

/// The fighters' gameplay files by the game's character id (0x48C311 + 0x68 p).
pub fn fighter(chr: u8) -> &'static str {
    match chr {
        0 => "zack",
        1 => "tina",
        2 => "janlee",
        3 => "karate",
        4 => "ryu",
        6 => "genfu",
        7 => "hika",
        8 => "bayman",
        9 => "bass",
        12 => "leifang",
        13 => "ayane",
        17 => "tengu",
        24 => "sambo",
        _ => "kasumi",
    }
}

/// commands::Fight with the script state the RAM holds (`code`: the players' look_code lengths).
pub fn all(r: &Ram, code: [u32; 2]) -> Fight {
    let mut f = r.fight();
    (f.lang, f.f314, f.f35a, f.f35b) = (r.u8(0x491158), r.u8(0x64F314), r.u8(0x64F35A), r.u8(0x64F35B));
    (f.f0d2, f.e3c8, f.e4e2, f.e4e4) = (r.u8(0x64F0D2), r.u8(0x64E3C8), r.u8(0x64E4E2), r.u8(0x64E4E4));
    f.e3cc = f32::from_bits(r.u32(0x64E3CC));
    for (i, t) in f.trails.iter_mut().enumerate() {
        let a = 0x52FE60 + 0x20 * i as u32;
        *t = Trail { w: [r.u32(a), r.u32(a + 4), r.u32(a + 8)], h10: r.u16(a + 0x10), b12: r.u8(a + 0x12) };
    }
    for i in 0..4 {
        (f.e258[i], f.e260[i]) = (r.u8(0x64E258 + i as u32), r.u8(0x64E260 + i as u32));
    }
    for p in 0..2u32 {
        let (b, h, w, q) = (|a: u32| r.u8(a + p), |a: u32| r.u16(a + 2 * p), |a: u32| r.u32(a + 4 * p), |a: u32| r.u8(a + 2 * p));
        let wf = |a: u32| f32::from_bits(w(a));
        let s = &mut f.sides[p as usize];
        let ps = 0x48C310 + 0x68 * p;
        (s.b36, s.b49, s.b55, s.b56, s.b63, s.b65) = (r.u8(ps + 0x36), r.u8(ps + 0x49), r.u8(ps + 0x55), r.u8(ps + 0x56), r.u8(ps + 0x63), r.u8(ps + 0x65));
        let c = &mut s.sc;
        c.at = at(r, w(0x64F150));
        c.f110 = b(0x64F110);
        (c.f0f8, c.f100, c.f108, c.f128, c.f138, c.f160, c.f168, c.f178) = (h(0x64F0F8), b(0x64F100), b(0x64F108), b(0x64F128), b(0x64F138), b(0x64F160), h(0x64F168), b(0x64F178));
        c.f170 = h(0x64F170);
        (c.f188, c.f190, c.f1a0, c.f1c8, c.f1d0, c.f1d8, c.f1f0, c.f200) = (wf(0x64F188), wf(0x64F190), h(0x64F1A0), b(0x64F1C8), wf(0x64F1D0), b(0x64F1D8), h(0x64F1F0), h(0x64F200));
        (c.f208, c.f210, c.f218, c.f240, c.f250, c.f258, c.f260, c.f268) = (h(0x64F208) as i16, h(0x64F210) as i16, h(0x64F218), b(0x64F240), b(0x64F250), b(0x64F258), h(0x64F260), b(0x64F268));
        (c.f270, c.f278, c.f280, c.f290, c.f298, c.f2a0, c.f2a8, c.f2b0) = (b(0x64F270), b(0x64F278), b(0x64F280), w(0x64F290) as i32, w(0x64F298) as i32, wf(0x64F2A0), h(0x64F2A8), b(0x64F2B0));
        (c.f2b8, c.f2c0, c.f2c8, c.f2d0, c.f2d8, c.f2f0, c.f2f8) = (b(0x64F2B8), b(0x64F2C0), wf(0x64F2C8), wf(0x64F2D0), b(0x64F2D8), b(0x64F2F0), b(0x64F2F8));
        (c.f300, c.f310, c.f340, c.f350, c.f358, c.f360, c.f368, c.f370) = ([q(0x64F300), q(0x64F301)], h(0x64F310), h(0x64F340), h(0x64F350), b(0x64F358), h(0x64F360), b(0x64F368), b(0x64F370));
        (c.f130, c.f220, c.f230, c.f318, c.f320, c.f328, c.f330, c.f338) = (h(0x64F130), b(0x64F220), h(0x64F230), b(0x64F318), wf(0x64F320), h(0x64F328), h(0x64F330), h(0x64F338));
        (c.f380, c.f388, c.f390, c.f398, c.f3a0, c.f3a8) = (h(0x64F380), h(0x64F388) as i16, b(0x64F390), b(0x64F398), b(0x64F3A0), b(0x64F3A8));
        c.f3e0 = [0, 1, 2].map(|i| r.u8(0x64F3E0 + 4 * p + i) as i8);
        (c.f3e8, c.f3f0) = ([q(0x64F3E8), q(0x64F3E9)], [q(0x64F3F0), q(0x64F3F1)]);
        let m = 0x530CE0 + 0x34 * p;
        let mf = |o: u32| f32::from_bits(r.u32(m + o));
        (c.m0, c.m4, c.mc, c.m22, c.m24) = (mf(0), mf(4), r.u32(m + 0xC) as i32, r.u16(m + 0x22) as i16, mf(0x24));
        (c.m14, c.m18, c.m1c, c.m2c, c.m30) = (r.u32(m + 0x14) as i32, r.u32(m + 0x18) as i32, r.u32(m + 0x1C) as i32, r.u32(m + 0x2C), r.u32(m + 0x30));
        let pair = |a: u32| [r.u8(a), r.u8(a + 1)];
        c.hp19 = std::array::from_fn(|i| pair(0x48C250 + 0x1E * p + 2 * i as u32));
        c.hp20 = std::array::from_fn(|i| pair(0x48C290 + 0x20 * p + 2 * i as u32));
        c.hp34 = std::array::from_fn(|i| pair(0x48B5E0 + 8 * p + 2 * i as u32));
        let sq = 0x531870 + 0x28 * p;
        (c.sn, c.sounds, c.s1c, c.s20, c.s22, c.s24) = (r.u32(sq), std::array::from_fn(|i| r.u32(sq + 8 + 4 * i as u32)), r.u16(sq + 0x1C), r.u16(sq + 0x20), r.u16(sq + 0x22), r.u8(sq + 0x24));
        (c.e440, c.e590, c.e438, c.fcb0, c.fb10, c.x0818) = (h(0x64E440) as i16, h(0x64E590), b(0x64E438), b(0x64FCB0), b(0x64FB10), b(0x650818));
        (c.x2fe38, c.x2fe3a) = (r.u8(0x52FE38 + 0x1C * p), r.u8(0x52FE3A + 0x1C * p));
        (c.f0d8, c.f140, c.f148, c.f228, c.f238, c.f288, c.f2e0, c.f2e8) = (b(0x64F0D8), b(0x64F140), h(0x64F148), b(0x64F228), wf(0x64F238), b(0x64F288), h(0x64F2E0), b(0x64F2E8));
        (c.f308, c.f378, c.f3b0, c.f3b8, c.f3c0) = (b(0x64F308) as i8, b(0x64F378), h(0x64F3B0) as i16, h(0x64F3B8), h(0x64F3C0));
        c.f3d0 = wf(0x64F3D0);
        (c.m8, c.m10, c.m20, c.s4) = (mf(8), r.u32(m + 0x10) as i32, r.u16(m + 0x20) as i16, r.u32(sq + 4));
        (c.f120, c.f1f8, c.f1e0, c.f1e8, c.f248, c.f3c8, c.f1a8, c.f1c0) = (h(0x64F120), h(0x64F1F8), wf(0x64F1E0), h(0x64F1E8), h(0x64F248), wf(0x64F3C8), w(0x64F1A8), h(0x64F1C0));
        s.mp = play(r, p);
        s.sk = body(r, p, code);
    }
    (f.e4df, f.e312, f.e570, f.e574) = (r.u8(0x64E4DF), r.u8(0x64E312), f32::from_bits(r.u32(0x64E570)), f32::from_bits(r.u32(0x64E574)));
    (f.ef62, f.e35b, f.e308, f.f0d1, f.ee3b, f.e35a) = (r.u8(0x64EF62), r.u8(0x64E35B), r.u8(0x64E308), r.u8(0x64F0D1) as i8, r.u8(0x64EE3B), r.u8(0x64E35A));
    (f.f0d0, f.f4a8, f.e309, f.e2f0, f.e3d0) = (r.u8(0x64F0D0), r.u8(0x64F4A8), r.u8(0x64E309), r.u8(0x64E2F0), r.u8(0x64E3D0));
    f.f3f4 = r.u8(0x64F3F4);
    let f4 = |a: u32| f32::from_bits(r.u32(a));
    f.x4f1b90 = std::array::from_fn(|p| std::array::from_fn(|i| f4(0x4F1B90 + 12 * p as u32 + 4 * i as u32)));
    (f.cam, f.e4f1, f.x30e8, f.x3102) = (camera(r), r.u8(0x64E4F1), r.u32(0x6530E8) as i32, r.u16(0x653102));
    f.x3100 = [r.u8(0x653100), r.u8(0x653101)];
    f.lamp_flash = r.u16(0x6530F2);
    f.lamps = std::array::from_fn(|i| (r.u8(0x67FA3C + 0x28 * i as u32), r.u16(0x67FA38 + 0x28 * i as u32)));
    let (sh, fl) = (|a: u32| r.u16(a) as i16, |a: u32| f32::from_bits(r.u32(a)));
    let s = &mut f.s38;
    s.bolts = std::array::from_fn(|i| (r.u16(0x5F7A7C + 0x20 * i as u32), r.u32(0x5F7A74 + 0x20 * i as u32) as i32));
    (s.flash, s.flicker, s.flip) = ((sh(0x5F7B3C), r.u32(0x5F7B34) as i32, r.u32(0x5F7B38), sh(0x5F7B3E)), fl(0x650A08), r.u16(0x5F7B46));
    (s.cycle, s.beat, s.spin, s.level) = (sh(0x5F7B6C), sh(0x5F7B6E), r.u32(0x5F7B64) as i32, fl(0x5F7B60));
    (s.smoke, s.was_e308, s.intro) = ((r.u32(0x5F7B7C), r.u32(0x5F7B78)), r.u8(0x5F7B43), [r.u16(0x5F7B4C), r.u16(0x5F7B4E)]);
    s.splash = std::array::from_fn(|i| (r.u16(0x5E2844 + 0x30 * i as u32), sh(0x5E2846 + 0x30 * i as u32)));
    (f.x081d, f.x081e, f.x2da8) = (r.u8(0x65081D), r.u8(0x65081E), r.u8(0x652DA8));
    f.x329c = r.u16(0x65329C);
    f.s5 = [r.u32(0x650874), r.u32(0x65307C)];
    if f.e2e0 == 5 {
        f.spray_pause = r.u16(0x653078);
        f.turbines = std::array::from_fn(|i| r.u16(0x67B7D0 + i as u32 * 0x54));
    }
    f.s20 = [u16::from(r.u8(0x688064)), r.u16(0x688062), r.u16(0x65327C)];
    // the physics task's first records (0x447530 + 0x5D00p + 0x1AC0): of kind 5 the wings (skeleton::Wing at +0x10;
    // the keys followed: +0x2C bone 0's pointer, at the rest ones +0x44 or in its table +0x38, 6 bytes a key)
    for (p, a) in [0x448FF0u32, 0x44ECF0].into_iter().enumerate() {
        if r.u32(a) != 5 {
            continue;
        }
        let w = &mut f.sides[p].wing;
        (w.mode, w.speed, w.phase, w.looping) = (r.u8(a + 0x10), r.u8(a + 0x11), r.u8(a + 0x12), r.u8(a + 0x13));
        (w.count, w.frame) = (r.u16(a + 0x14) as i16, r.u16(a + 0x16));
        w.ang = std::array::from_fn(|b| std::array::from_fn(|i| r.u16(a + 0x1A + 6 * b as u32 + 2 * i as u32)));
        let (cur, table, rest) = (r.u32(a + 0x2C), r.u32(a + 0x38), r.u32(a + 0x44));
        w.key = (cur != rest).then(|| (cur.wrapping_sub(table) / 6) as u16);
    }
    // the hands' players (face::Hand: 0x668670 + 0x50p + 0x28 a hand), their waits to be drawn and the round's fight
    // the frame before / all to draw (0x667C80 + 0x78p: +0x44 + 4 a hand, +0xD, +0x28) and the chests' springs
    // (face::Chest: 0x667900 + 0x80p, the weight drawn [668660 + 4p])
    let fl = |a: u32| f32::from_bits(r.u32(a));
    let v3 = |a: u32| [0, 4, 8].map(|o| fl(a + o));
    for p in 0..2u32 {
        let i = p as usize;
        for k in 0..2u32 {
            let (a, h) = (0x668670 + 0x50 * p + 0x28 * k, &mut f.hands[i][k as usize]);
            (h.t, h.rate, h.pose, h.next, h.last) = (fl(a + 8), fl(a + 0xC), r.u16(a + 0x18) as i16, r.u16(a + 0x1A) as i16, r.u16(a + 0x1C) as i16);
            h.wait = r.u32(0x667CC4 + 0x78 * p + 4 * k) as i32;
        }
        (f.hands_fight[i], f.hands_force[i]) = (r.u8(0x667C8D + 0x78 * p) != 0, r.u32(0x667CA8 + 0x78 * p) != 0);
        let (a, c) = (0x667900 + 0x80 * p, &mut f.chests[i]);
        (c.at, c.at_was, c.off, c.off_was, c.d) = (v3(a + 0x10), v3(a + 0x20), v3(a + 0x30), v3(a + 0x40), v3(a + 0x50));
        (c.drop, c.vel, c.w, c.settle, c.out) = (fl(a + 0x64), fl(a + 0x68), fl(a + 0x6C), r.u8(a + 0x70), fl(0x668660 + 4 * p));
    }
    // the HUD's text records (hud::Msgs; words)
    let (m, w) = (&mut f.msgs, |a: u32| r.u32(a) as i32);
    for p in 0..2u32 {
        let i = p as usize;
        m.was[i] = r.u8(0x64DDA8 + p);
        m.rows[i] = std::array::from_fn(|k| r.u32(0x669C08 + 0x24 * p + 4 * k as u32) as u8);
        let c = 0x669C50 + 0x10 * p;
        m.combo[i] = (w(c), r.u32(c + 4) as u8, w(c + 8), w(c + 12));
        (m.critical[i], m.close[i], m.hold[i]) = ((w(0x669C70 + 8 * p), w(0x669C74 + 8 * p)), (w(0x669C80 + 8 * p), w(0x669C84 + 8 * p)), (w(0x669CC0 + 8 * p), w(0x669CC4 + 8 * p)));
        let (k, t) = (0x669C90 + 12 * p, 0x669CA8 + 12 * p);
        (m.counter[i], m.chain[i]) = ((r.u32(k) as u8, w(k + 4), w(k + 8)), (r.u32(t) as u8, w(t + 4), w(t + 8)));
    }
    if f.e2e0 == 0 {
        let fl = |a: u32| f32::from_bits(r.u32(a));
        let base = 0x1C6_0000;
        let s = &mut f.s0;
        s.puff = std::array::from_fn(|i| {
            let a = base + 0x40 * i as u32;
            doa2::camera::Puff {
                at: [fl(a), fl(a + 4), fl(a + 8)],
                way: [fl(a + 0x10), fl(a + 0x14), fl(a + 0x18)],
                r: r.u32(a + 0x24),
                size: [fl(a + 0x28), fl(a + 0x2C)],
                age: r.u32(a + 0x30) as i32,
                list: r.u16(a + 0x34) as i16,
                kind: r.u8(a + 0x36) as i8,
                used: r.u8(a + 0x37) as i8,
            }
        });
        s.list = std::array::from_fn(|i| r.u32(0x66F1B0 + 4 * i as u32).wrapping_sub(base) / 0x40);
        s.last = r.u32(0x66F2B0) as i32;
        s.feet = std::array::from_fn(|p| std::array::from_fn(|k| r.u32(0x66F2B8 + 0x14 * p as u32 + 4 * k as u32) as i32));
        s.puffer = std::array::from_fn(|e| {
            let a = 0x66F2E0 + 0x20 * e as u32;
            ([fl(a), fl(a + 4), fl(a + 8)], r.u32(a + 0x10) as i32, r.u32(a + 0x14) as i32, r.u32(a + 0x18) as i32)
        });
        s.wait = r.u16(0x652FD8) as i16;
        s.held = [r.u8(0x652FD0) != 0, r.u8(0x652FD1) != 0];
    }
    if f.e2e0 == 37 {
        let (h, w, fl) = (|a: u32| r.u16(a) as i16, |a: u32| r.u32(a) as i32, |a: u32| f32::from_bits(r.u32(a)));
        f.s37 = doa2::camera::Fire {
            frames: w(0x69256C),
            flicker: fl(0x692564),
            glow: fl(0x692570),
            was: std::array::from_fn(|i| r.u8(0x692574 + i as u32)),
            burn: std::array::from_fn(|i| (h(0x693034 + 0x10 * i as u32), h(0x693036 + 0x10 * i as u32))),
            sparks: std::array::from_fn(|i| (h(0x693180 + 0x3C * i as u32), r.u8(0x69318A + 0x3C * i as u32))),
            flames: std::array::from_fn(|i| h(0x693D30 + 0x60 * i as u32)),
            blast: [w(0x694160), w(0x694164), w(0x694168)],
        };
    }
    if f.e2e0 == 19 {
        let b = |a: u32| r.u8(a);
        f.s19 = doa2::camera::Fences {
            obj: std::array::from_fn(|i| b(0x686600 + i as u32)),
            rec: std::array::from_fn(|i| b(0x686E20 + i as u32)),
            order: std::array::from_fn(|i| b(0x686E48 + i as u32)),
            zone: [b(0x653258), b(0x653259)],
            state: b(0x65325A),
            timer: r.u16(0x65325C),
            last: b(0x65325E) as i8,
            count: b(0x65325F),
            both: b(0x653260),
            was: [b(0x65324E), b(0x65324F)],
            fall: [b(0x650810), b(0x650811)],
            at: std::array::from_fn(|i| f32::from_bits(r.u32(0x686E38 + 4 * i as u32))),
            falls: std::array::from_fn(|i| r.u32(0x6865A0 + 4 * i as u32)),
            pieces: {
                let fl = |a: u32| f32::from_bits(r.u32(a));
                let v4 = |a: u32| -> [f32; 4] { std::array::from_fn(|j| fl(a + 4 * j as u32)) };
                doa2::camera::Pieces {
                    p: std::array::from_fn(|i| {
                        let a = 0x6870A0 + 0x3C * i as u32;
                        doa2::camera::Piece {
                            at: [fl(a), fl(a + 4), fl(a + 8)],
                            to: [fl(a + 0x10), fl(a + 0x14), fl(a + 0x18)],
                            turn: b(a + 0x1C),
                            frames: b(a + 0x1D),
                            left: b(a + 0x1E),
                            x20: r.u32(a + 0x20),
                            x24: fl(a + 0x24),
                            rot: [r.u32(a + 0x28), r.u32(a + 0x2C), r.u32(a + 0x30)],
                            x34: fl(a + 0x34),
                            falls: b(a + 0x38),
                        }
                    }),
                    stack: std::array::from_fn(|i| b(0x687EB0 + i as u32) as i8),
                    top: r.u32(0x653264).wrapping_sub(0x687EB0) as u8,
                    from: v4(0x687EF0),
                    kicks: std::array::from_fn(|i| b(0x687F00 + i as u32)),
                    kick_side: std::array::from_fn(|i| b(0x687FF0 + i as u32) as i8),
                    groups: std::array::from_fn(|i| b(0x687FE0 + i as u32)),
                    was: std::array::from_fn(|p| std::array::from_fn(|k| v4(0x687F30 + 0x40 * p as u32 + 0x10 * k as u32))),
                    x8f1: b(0x653261),
                    x8f8: b(0x653268),
                    x8f9: b(0x653269),
                    x8fa: b(0x65326A),
                    x8fc: b(0x65326C),
                    x8fd: b(0x65326D),
                    shake: [b(0x650818), b(0x650819)],
                }
            },
        };
    }
    if f.e2e0 == 31 {
        f.s31 = (r.u32(0x6533C0) as i32, f32::from_bits(r.u32(0x6533D4)), std::array::from_fn(|i| r.u32(0x68F6B8 + 0x30 * i as u32) as i32));
    }
    if f.e2e0 == 24 {
        let (b, h) = (|a: u32| r.u8(a), |a: u32| r.u16(a) as i16);
        f.s24 = std::array::from_fn(|i| {
            let a = 0x68D050 + 0x10 * i as u32;
            doa2::camera::Drift { kind: [b(a), b(a + 1)], life: b(a + 2) as i8, frame: b(a + 3), turn: [h(a + 4), h(a + 6)], spin: [h(a + 8), h(a + 0xA)], drawn: [h(a + 0xC), h(a + 0xE)] }
        });
    }
    if f.e2e0 == 9 && f.e4e1 == 2 {
        f.skip_replay = r.u8(0x64E342) != 0;
    }
    (f.e34e, f.e313, f.e343) = (r.u8(0x64E34E), r.u8(0x64E313), r.u8(0x64E343));
    if f.e2e0 == 5 || f.e2e0 == 13 && f.e34e == 1 || f.e2e0 == 21 && f.cam.x784 == 2 {
        f.fall_yaw = r.u32(0x4438E0 + 0x78C) as i32;
    }
    if f.e2e0 == 36 {
        f.cage = Some(doa2::stage::Cage {
            angle: f32::from_bits(r.u32(0x653474)),
            latched: r.u8(0x653478) != 0, // 0x7f marks an unused slot. Its counter can still contain the initial duration.
            wall: [0, 1].map(|i| {
                let n = r.u8(0x653448 + i);
                (n < 16 && r.u32(0x653450 + 4 * i) > 0).then_some(n / 2)
            }),
            impact: [0, 1].map(|i| if r.u8(0x653448 + i) == 0x7f { 0 } else { r.u32(0x653450 + 4 * i) }),
        });
    }
    let (h, fl) = (|a: u32| r.u16(0x5E1890 + a) as i16, |a: u32| f32::from_bits(r.u32(0x5E1890 + a)));
    f.sway = doa2::camera::Sway {
        kind: r.u8(0x5E1890),
        wave: [r.u8(0x5E1891), r.u8(0x5E1892)],
        h: std::array::from_fn(|i| h(4 + 2 * i as u32)),
        level: std::array::from_fn(|i| fl(0x10 + 4 * i as u32)),
        turn: std::array::from_fn(|i| h(0x28 + 2 * i as u32)),
        wait: std::array::from_fn(|i| h(0x38 + 2 * i as u32)),
        ring: std::array::from_fn(|i| std::array::from_fn(|k| fl(0x40 + 0x10 * i as u32 + 4 * k as u32))),
        at: r.u32(0x65082C),
    };
    let (h, fl) = (|a: u32| r.u16(a) as i16, |a: u32| f32::from_bits(r.u32(a)));
    let p = &mut f.replay;
    (p.newest, p.f404, p.oldest, p.cur, p.next, p.frac, p.size) = (h(0x64F402), h(0x64F404), h(0x64F406), h(0x64F408), h(0x64F40A), fl(0x64F410), h(0x64F428));
    (p.wrapped, p.same, p.f3fc, p.f3fd, p.f3fe, p.f3ff, p.f400) =
        (r.u8(0x64E3C5), [0, 1, 2].map(|i| r.u8(0x64F3F8 + i)), r.u8(0x64F3FC), r.u8(0x64F3FD), r.u8(0x64F3FE), r.u8(0x64F3FF), r.u8(0x64F400));
    (p.time, p.int, p.time_was, p.int_was, p.phase_was) = (fl(0x64E2F4), r.u16(0x64E4F6), fl(0x652E20), r.u16(0x652E24), r.u8(0x652E26));
    // scene 3's loop: its thread's registers as its yield 0x20044C saved them (s3, s5, f20)
    if f.ed14 == 3 && f.e4e1 == 3 {
        (p.left, p.skip, p.speed) = (r.u32(0x6646E0) as i32, r.u8(0x664700), fl(0x664790));
    }
    f
}

/// The replay's ring (0x100000 + 0x190 i, [64F428] records; crate::replay::Rec) as the RAM holds it.
pub fn replay_ring(r: &Ram) -> doa2::replay::Ring {
    use kumite_game::dead_or_alive::doa2::replay::{Part, Rec, Ring};
    let n = r.u16(0x64F428).min(0x12C) as u32;
    // (+0x32.. is the stage's own: stage 9's lamps' flash, stage 37's fire, stage 19's fences; stage 8's 0x6530A8.. (0x32207C) and the
    // others' not ported)
    let stage = r.u8(0x64E2E0 + u32::from(r.u8(0x64E34E)));
    let nine = stage == 9;
    Ring(
        (0..n)
            .map(|i| {
                let a = 0x100000 + 0x190 * i;
                let f = |o: u32| f32::from_bits(r.u32(a + o));
                let h = |o: u32| r.u16(a + o) as i16;
                let part = |p: u32| {
                    let (k, b) = (0x10 + 16 * p, 0x50 + 0xA0 * p);
                    Part {
                        b4c: r.u8(a + k + 0xC),
                        b40: r.u8(a + k + 0xD),
                        b63: r.u8(a + k + 0xE),
                        alive: r.u8(a + k + 0xF),
                        pos: [f(b), f(b + 4), f(b + 8)],
                        rise: f(b + 0xC),
                        ends: std::array::from_fn(|l| [0, 4, 8].map(|o| f(b + 0x10 + 12 * l as u32 + o))),
                        limbs: std::array::from_fn(|l| std::array::from_fn(|j| h(b + 0x40 + 10 * l as u32 + 2 * j as u32))),
                        rot: std::array::from_fn(|k| std::array::from_fn(|j| h(b + 0x68 + 6 * k as u32 + 2 * j as u32))),
                        look: std::array::from_fn(|j| h(b + 0x74 + 2 * j as u32)),
                        scale: f(b + 0x7C),
                        yaw: r.u16(a + b + 0x88),
                        voice: r.u16(a + b + 0x8A),
                        f300: [r.u8(a + b + 0x90), r.u8(a + b + 0x91)],
                        flags: r.u8(a + b + 0x92),
                        s24: r.u8(a + b + 0x93),
                        fcb0: r.u8(a + b + 0x96),
                        // ours keeps only op 0x53's records (crate::replay::Part)
                        x8e: r.u16(a + b + 0x8E),
                        x8c: r.u16(a + b + 0x8C),
                    }
                };
                let mut head = [0; 16];
                for (i, h) in head.iter_mut().enumerate() {
                    *h = r.u8(a + i as u32);
                }
                Rec {
                    head,
                    sides: [part(0), part(1)],
                    stage: r.u16(a + 0x30),
                    flash: if stage == 5 {
                        r.u16(a + 0x32) & 0xFF00
                    } else if nine {
                        r.u16(a + 0x32)
                    } else {
                        0
                    },
                    lamp: if stage == 19 { [0; 2] } else { [r.u8(a + 0x49), r.u8(a + 0x4A)] },
                    fire: if stage == 37 { [r.u8(a + 0x38), r.u8(a + 0x39)] } else { [0; 2] },
                    fence: if stage == 19 { std::array::from_fn(|i| r.u8(a + 0x32 + i as u32)) } else { [0; 26] },
                }
            })
            .collect(),
    )
}

/// The main camera (slot 0 of 0x4438E0) and its globals as the RAM holds them (crate::camera::Camera).
pub fn camera(r: &Ram) -> Camera {
    const K: u32 = 0x4438E0;
    let f = |o: u32| f32::from_bits(r.u32(K + o));
    let (b, h, w) = (|o: u32| r.u8(K + o), |o: u32| r.u16(K + o), |o: u32| r.u32(K + o));
    let v3 = |o: u32| [f(o), f(o + 4), f(o + 8)];
    let v4 = |o: u32| [f(o), f(o + 4), f(o + 8), f(o + 12)];
    let mat = |o: u32| Mat([0, 0x10, 0x20, 0x30].map(|i| v4(o + i)));
    let view = |o: u32| View { eye: v3(o), target: v3(o + 0x10), pitch: w(o + 0x20) as i32, yaw: w(o + 0x24) as i32, x28: w(o + 0x28) as i32, dist: f(o + 0x2C), fov: f(o + 0x30), roll: f(o + 0x34) };
    let off = |p: u32| if (K..K + 0x860).contains(&p) { p - K } else { p };
    let track = |o: u32| Track {
        start: v4(o),
        mid: [v4(o + 0x10), v4(o + 0x20)],
        end: v4(o + 0x30),
        out: v4(o + 0x40),
        mat: off(w(o + 0x50)),
        kind: w(o + 0x6C) as i32,
        last: w(o + 0x70) as i32,
        ease: w(o + 0x74) as i32,
        total: w(o + 0x78) as i32,
        step: w(o + 0x7C) as i32,
        sub: w(o + 0x80) as i32,
        wait: w(o + 0x84) as i32,
        count: w(o + 0x88) as i32,
        x8c: w(o + 0x8C) as i32,
        pc: w(o + 0x94),
    };
    let scalar = |o: u32| Scalar {
        cur: f(o + 0x10),
        prev: f(o + 0x14),
        val: f(o + 0x18),
        src: w(o + 0x1C),
        kind: w(o + 0x34) as i32,
        x3c: w(o + 0x3C) as i32,
        x40: w(o + 0x40) as i32,
        x44: w(o + 0x44) as i32,
        wait: w(o + 0x48) as i32,
        count: w(o + 0x4C) as i32,
        x50: w(o + 0x50) as i32,
        pc: w(o + 0x54),
    };
    let rec = |p: u32| {
        let o = 0x29E0 + 0x20 * p;
        Rec { pos: v3(o), b10: b(o + 0x10), b11: b(o + 0x11), b12: b(o + 0x12), b13: b(o + 0x13), b14: b(o + 0x14), b15: b(o + 0x15) }
    };
    let last = |p: u32| {
        let o = 0x2A20 + 0x20 * p;
        let g = |i: u32| b(o + i);
        Last { pos: v3(o), h10: h(o + 0x10), h12: h(o + 0x12), b14: g(0x14), b15: g(0x15), b16: g(0x16), b17: g(0x17), b18: g(0x18), b19: g(0x19), b1a: g(0x1A), b1b: g(0x1B) }
    };
    let e = |a: u32| f32::from_bits(r.u32(a));
    Camera {
        cur: view(0),
        want: view(0x38),
        keep: view(0x70),
        fin: view(0xA8),
        was: [view(0x818), view(0x7E0)],
        xe0: f(0xE0),
        xe4: f(0xE4),
        xe8: f(0xE8),
        xf0: f(0xF0),
        xf4: f(0xF4),
        xf8: f(0xF8),
        x100: w(0x100) as i32,
        x104: w(0x104) as i32,
        x108: w(0x108) as i32,
        x10c: f(0x10C),
        x110: f(0x110),
        x114: f(0x114),
        x118: f(0x118),
        x11c: f(0x11C),
        x120: f(0x120),
        x128: f(0x128),
        x12c: f(0x12C),
        x130: f(0x130),
        x138: w(0x138) as i32,
        x13c: w(0x13C) as i32,
        x140: w(0x140) as i32,
        x144: f(0x144),
        x148: f(0x148),
        x14c: f(0x14C),
        x3c0: h(0x3C0) as i16,
        x3c2: h(0x3C2) as i16,
        x3c4: std::array::from_fn(|i| b(0x3C4 + i as u32)),
        shake: w(0x3E4),
        x3e8: b(0x3E8),
        x3e9: b(0x3E9),
        x3ea: b(0x3EA),
        x3eb: b(0x3EB) as i8,
        x3ec: b(0x3EC),
        x3ed: b(0x3ED),
        req: std::array::from_fn(|i| w(0x3F0 + 4 * i as u32)),
        x408: b(0x408),
        x409: b(0x409),
        x410: f(0x410),
        x414: f(0x414),
        x418: w(0x418) as i32,
        x41c: b(0x41C),
        tracks: [track(0x420), track(0x4C0)],
        scalars: [scalar(0x560), scalar(0x5BC)],
        stage: mat(0x620),
        players: [mat(0x660), mat(0x6A0)],
        stage_was: mat(0x6E0),
        x720: w(0x720),
        x724: w(0x724) as i32,
        x728: w(0x728) as i32,
        x72c: w(0x72C),
        x730: w(0x730),
        x734: b(0x734),
        x735: b(0x735),
        x737: b(0x737),
        x740: w(0x740) as i32,
        x744: w(0x744) as i32,
        x784: h(0x784) as i16,
        x786: h(0x786) as i16,
        x788: h(0x788) as i16,
        x78a: h(0x78A) as i16,
        x790: w(0x790) as i32,
        x794: w(0x794) as i32,
        x798: h(0x798),
        x79a: h(0x79A),
        x764: w(0x764),
        x768: w(0x768) as i32,
        x76c: w(0x76C) as i32,
        x770: w(0x770) as u16,
        x772: (w(0x770) >> 16) as u16,
        x774: w(0x774) as u16 as i16,
        x776: (w(0x774) >> 16) as u16 as i16,
        x7b0: b(0x7B0),
        x7b1: b(0x7B1),
        x7b2: b(0x7B2),
        x7b3: b(0x7B3),
        x7b4: b(0x7B4),
        x7c0: f(0x7C0),
        x7c4: h(0x7C4),
        x7c6: h(0x7C6),
        x7c9: b(0x7C9),
        x7ca: b(0x7CA),
        x7cb: b(0x7CB),
        x7cc: b(0x7CC),
        x7cd: b(0x7CD),
        x7ce: b(0x7CE),
        x7cf: b(0x7CF),
        x7d0: b(0x7D0),
        x7d1: b(0x7D1),
        x7d2: b(0x7D2),
        x7d3: b(0x7D3),
        x7d5: b(0x7D5),
        x7d6: b(0x7D6),
        x7d7: b(0x7D7),
        x7d8: b(0x7D8),
        x7d9: b(0x7D9),
        x7da: b(0x7DA),
        x7db: b(0x7DB),
        x7dc: b(0x7DC),
        x7dd: b(0x7DD),
        x7de: b(0x7DE),
        x7df: b(0x7DF),
        x850: b(0x850),
        x851: b(0x851),
        rec: [rec(0), rec(1)],
        last: [last(0), last(1)],
        x2a60: v3(0x2A60),
        x2a70: w(0x2A70) as i32,
        x2a74: b(0x2A74),
        x2a80: w(0x2A80),
        x2a84: b(0x2A84),
        x2a86: b(0x2A86),
        x2a88: b(0x2A88),
        e470: r.u32(0x64E470) as i32,
        e480: [e(0x64E480), e(0x64E484), e(0x64E488)],
        e490: [e(0x64E490), e(0x64E494), e(0x64E498)],
        e468: r.u32(0x64E468) as i32,
        e46c: r.u32(0x64E46C) as i32,
        e4a0: e(0x64E4A0),
        e464: r.u8(0x64E464),
        e465: r.u8(0x64E465),
    }
}

/// Player `p`'s skeleton (crate::skeleton::Body) as the RAM holds it.
pub fn body(r: &Ram, p: u32, code: [u32; 2]) -> skeleton::Body {
    let f = |a: u32| f32::from_bits(r.u32(a));
    let v4 = |a: u32| [f(a), f(a + 4), f(a + 8), f(a + 12)];
    let mat = |a: u32| Mat([0, 0x10, 0x20, 0x30].map(|o| v4(a + o)));
    let sh = 0x52FE20 + 0x1C * p;
    skeleton::Body {
        yaw: r.u32(0x64F1B0 + 4 * p) as i32,
        kept_yaw: r.u32(0x64F1B8 + 4 * p) as i32,
        f118: r.u8(0x64F118 + p) as i8,
        tilt: r.u16(0x64F158 + 4 * p) as i16,
        tilt_at: r.u16(0x64F15A + 4 * p) as i16,
        mirror: r.u8(0x64F348 + p),
        shift: std::array::from_fn(|i| f(sh + 4 * i as u32)),
        shift_k: r.u8(sh + 0x19),
        rise: f(0x52FEC4 + 16 * p),
        root: mat(0x48C3E0 + 0x40 * p),
        bones: std::array::from_fn(|b| mat(0x48C4E0 + 0x5C0 * p + 0x40 * b as u32)),
        limbs: std::array::from_fn(|i| {
            let a = 0x530D50 + 0x200 * p + 0x80 * i as u32;
            Ik {
                len: f(a + 4),
                len2: f(a + 8),
                upper: f(a + 0xC),
                lower: f(a + 0x10),
                reach: f(a + 0x14),
                reach2: f(a + 0x18),
                upper2: f(a + 0x1C),
                lower2: f(a + 0x20),
                root: v4(a + 0x30),
                fix: v4(a + 0x40),
                end: v4(a + 0x50),
                dir: v4(a + 0x70),
            }
        }),
        fwd: v4(0x531150 + 16 * p),
        up: v4(0x531170 + 16 * p),
        spheres: std::array::from_fn(|i| v4(0x48B360 + 0x100 * p + 16 * i as u32)),
        radius: std::array::from_fn(|i| f(0x48B560 + 0x40 * p + 4 * i as u32)),
        capsules: std::array::from_fn(|i| {
            let a = 0x48B7B0 + 0x200 * p + 0x20 * i as u32;
            [v4(a), v4(a + 0x10)]
        }),
        cap_radius: std::array::from_fn(|i| f(0x48BBB0 + 0x40 * p + 4 * i as u32)),
        nudged: r.u8(0x64F0E0 + p) as i8,
        nudge: [0, 4, 8].map(|o| f(0x52FDF0 + 16 * p + o)),
        joints: std::array::from_fn(|i| v4(0x48F2E0 + 0x110 * p + 16 * i as u32)),
        joints_was: std::array::from_fn(|i| [0, 0x10].map(|o| v4(0x48BE90 + 0x1E0 * p + 0x20 * i as u32 + o))),
        scale: f(0x48F720 + 4 * p),
        hits: std::array::from_fn(|i| v4(0x48BC30 + 0xF0 * p + 16 * i as u32)),
        hit_radius: std::array::from_fn(|i| f(0x48BE10 + 0x3C * p + 4 * i as u32)),
        look: {
            let a = 0x52FC90 + 0x60 * p;
            skeleton::Look {
                target: [f(a), f(a + 4), f(a + 8)],
                dist: f(a + 0x10),
                height: f(a + 0x14),
                on: r.u32(a + 0x18) != 0,
                // (offsets from the program's bytes, which end at the points +0x18)
                pc: Some(r.u32(a + 0x1C)).filter(|&q| q != 0).map(|q| (q + code[p as usize]).wrapping_sub(r.u32(a + 0x18)) as u16),
                src: [0x20, 0x28].map(|o| {
                    let (m, q) = (r.u32(a + o), r.u32(a + o + 4));
                    let k = [0, 0x48C3E0 + 0x40 * p, 0x48C4E0 + 0x5C0 * p, 0x48C520 + 0x5C0 * p, 0x48C560 + 0x5C0 * p, 0x48AE20].iter().position(|&x| x == m).map_or(0xFF, |k| k as u8);
                    (k, Some(q).filter(|&q| q != 0).map(|q| (q.wrapping_sub(r.u32(a + 0x18)) / 12) as u16))
                }),
                time: f(a + 0x44),
                dur: f(a + 0x48),
                h4c: r.u16(a + 0x4C),
                ang: std::array::from_fn(|i| r.u16(a + 0x30 + 2 * i as u32)),
                kind: r.u8(a + 0x4E) as i8,
                side: r.u8(a + 0x4F) as i8,
                held: r.u8(a + 0x50),
            }
        },
    }
}

/// Player `p`'s motion playback (crate::mot::Play) as the RAM holds it: the curves' key pointers as offsets in the
/// motion file the root's x curve reads (Kasumi's and Ayane's from their bins' [22], the common one at 0xA40000).
pub fn play(r: &Ram, p: u32) -> Play {
    let bases = [(0u8, r.u32(0xB40058)), (1, r.u32(0xEA8058)), (2, 0xA40000)];
    let file = |at: u32| bases.iter().filter(|b| b.1 <= at).max_by_key(|b| b.1).copied().unwrap_or((0, 0));
    let curve = |a: u32| Curve {
        on: r.u16(a) as i16,
        t0: r.u16(a + 2) as i16,
        t1: r.u16(a + 4) as i16,
        dt: r.u16(a + 6) as i16,
        at: r.u32(a + 8).wrapping_sub(file(r.u32(a + 8)).1),
        c: [0xC, 0x10, 0x14, 0x18].map(|o| f32::from_bits(r.u32(a + o))),
    };
    let three = |a: u32| [0, 0x1C, 0x38].map(|o| curve(a + o));
    let f = |a: u32| f32::from_bits(r.u32(a));
    let i = |a: u32| r.u32(a) as i32;
    let buf = 0x5311F0 + 0x330 * p;
    let k = |ptr: u32| (ptr.wrapping_sub(buf) / 0x110) as u8;
    let pose = |b: u32| Pose {
        root: [f(b), f(b + 4), f(b + 8)],
        rot: [0x10, 0x20, 0x30].map(|o| [i(b + o), i(b + o + 4), i(b + o + 8)]),
        limbs: [0, 1, 2, 3].map(|l| {
            let a = b + 0x40 + 0x30 * l;
            Limb { pos: [f(a), f(a + 4), f(a + 8)], rot: [i(a + 0x10), i(a + 0x14), i(a + 0x18)], hinge: [i(a + 0x20), i(a + 0x24)] }
        }),
        frame: i(b + 0x100),
    };
    let (limbs, rots, hinges) = (0x530340 + 0x1A4 * p, 0x530688 + 0x24C * p, 0x530B20 + 0xE0 * p);
    Play {
        file: file(r.u32(limbs + 0x150 + 8)).0,
        root: three(limbs + 0x150),
        rot: [0, 1, 2].map(|g| three(rots + 0x54 * g)),
        limb_pos: [0, 1, 2, 3].map(|l| three(limbs + 0x54 * l)),
        limb_rot: [0, 1, 2, 3].map(|l| three(rots + 0xFC + 0x54 * l)),
        hinge: [0, 1, 2, 3].map(|l| [curve(hinges + 0x38 * l), curve(hinges + 0x38 * l + 0x1C)]),
        poses: [0, 1, 2].map(|j| pose(buf + 0x110 * j)),
        slots: [0, 4, 8].map(|o| k(r.u32(0x5311D0 + 12 * p + o))),
        cur: k(r.u32(0x64F3D8 + 4 * p)),
        delta: [f(0x52FEA0 + 16 * p), f(0x52FEA4 + 16 * p), f(0x52FEA8 + 16 * p)],
        last: [f(0x52FEE0 + 12 * p), f(0x52FEE8 + 12 * p)],
        from: [f(0x52FEC0 + 16 * p), f(0x52FEC8 + 16 * p)],
        slow: [f(0x52FF60 + 16 * p), f(0x52FF68 + 16 * p)],
        target: {
            let (r, l, h) = (0x5300A0 + 0xF0 * p, 0x530280 + 0x40 * p, 0x530300 + 0x20 * p);
            let three = |a: u32| [i(a), i(a + 4), i(a + 8)];
            Pose {
                root: [0.0, f(0x64F198 + 4 * p), 0.0],
                rot: [three(r + 0x50), three(r + 0x60), three(r + 0x40)],
                limbs: [0, 1, 2, 3].map(|k| Limb { pos: [f(l + 0x10 * k), f(l + 0x10 * k + 4), f(l + 0x10 * k + 8)], rot: three(r + 0x10 * k), hinge: [i(h + 8 * k), i(h + 8 * k + 4)] }),
                frame: 0,
            }
        },
    }
}

/// A script pointer as (bin, move, word): the script with the greatest start at or before it (the first such move).
pub fn at(r: &Ram, ptr: u32) -> At {
    let mut best = (0, At::default());
    for (bin, t) in tables(r) {
        for id in 0..1024 {
            let s = r.u32(t + 4 * id);
            if s != 0 && s <= ptr && s > best.0 {
                best = (s, At { bin, id: id as u16, word: ((ptr - s) / 2) as u16 });
            }
        }
    }
    best.1
}

/// m2's fixture, in two files under 200 KB (its frames to 2500, then the rest).
pub fn m2() -> Value {
    let [mut a, mut b] = [include_str!("../frame_vs_m2.json"), include_str!("../frame_vs_m2b.json")].map(|t| serde_json::from_str::<Value>(t).unwrap()["m2"].take());
    for k in ["pads", "hashes"] {
        let rest = std::mem::take(b[k].as_array_mut().unwrap());
        a[k].as_array_mut().unwrap().extend(rest);
    }
    a
}

/// The face players (kumite_game::dead_or_alive::doa2::face::Morph: channel 0 0x667EB8 + 0x154p, channel 2 0x6682B8 + 0x138p) with their
/// voices and next keys `keys` (tests/frame.rs face_keys).
pub fn faces(f: &mut Fight, r: &Ram, keys: [[Option<(u16, u16)>; 2]; 2]) {
    for p in 0..2u32 {
        for (ch, a) in [0x667EB8 + 0x154 * p, 0x6682B8 + 0x138 * p].into_iter().enumerate() {
            let m = &mut f.faces[p as usize][ch];
            let fl = |o: u32| f32::from_bits(r.u32(a + o));
            (m.keys, m.played, m.length) = (keys[p as usize][ch], fl(8), fl(0xC));
            (m.from, m.to, m.weights) = (std::array::from_fn(|i| fl(0x10 + 4 * i as u32)), std::array::from_fn(|i| fl(0x70 + 4 * i as u32)), std::array::from_fn(|i| fl(0xD0 + 4 * i as u32)));
        }
    }
}
