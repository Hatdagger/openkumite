//! Tekken 4's particle effects (hits, guards, the moves' sparks and dust) as the PS2 runs them: 0x23CAF8(kind, at) turns
//! the strike's direction into a pitch and a yaw, 0x23C3F0 spawns the kind's particles (table 0x322A80, the pack's
//! `t4/effects/effects.json`), each frame the kind's function (table 0x322488 by `type`) moves one and 0x23B038 queues
//! it for the draw 0x23B0F8: a square on the screen (or flat on the floor) of the kind's picture, its colour by the
//! row's RGBA (128 = 1), added or blended. Places are the fight's (mm, y up); drawing only, nothing feeds the rules.

use crate::tekken;
use crate::tekken::vfx::{Blend, Sprite};
use glam::{Mat4, Vec3};
use serde::Deserialize;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::path::Path;

/// A kind (a row of 0x322A80, ok_tekken4_converter `effects::kind`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Kind {
    #[serde(rename = "type")]
    pub kind: u8,
    pub rgba: [u8; 4],
    pub slot: i16,
    pub blend: u8,
    pub flags: u8,
    pub scale: [i16; 3],
    pub alpha: i16,
    pub depth: i16,
    pub size: i16,
    pub z: i16,
    pub bounds: i16,
    pub count: i16,
    pub life: i16,
    pub spread: [u8; 3],
    pub gravity: i8,
    pub alpha_to: u16,
    pub size_to: u16,
    pub speed: i16,
    pub speed_var: u8,
    pub tilt: i8,
    pub turn: i8,
    pub cone: u8,
    pub life_var: u8,
    pub size_var: u8,
    /// Type 5's kind (+0x32).
    pub next: u8,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Slot {
    cell: u32,
    frames: u32,
}

/// The pack's effects: the atlas' layout, its slots and the kinds; the attackers' rows (0x322540) and each fighter
/// slot's row and its own pictures and curves (`t4/effects/attack_<k>.json`).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Data {
    pub picture: String,
    pub columns: u32,
    pub rows: u32,
    slots: Vec<Slot>,
    pub kinds: Vec<Kind>,
    #[serde(default)]
    attackers: Vec<Kind>,
    #[serde(default)]
    fighters: Vec<Option<Fighter>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct Fighter {
    row: usize,
    attack: String,
}

/// A fighter's own effect (0x23AE80 loads it into slots 0x21 + 3 side..): its row (0x23FEB0), its atlas and up to 3
/// slots, each `count` particles over `life` frames sampling `table` (life x count x [x, y, z, size, clear]).
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Attack {
    #[serde(skip)]
    row: Kind,
    pub picture: String,
    pub columns: u32,
    pub rows: u32,
    slots: Vec<AttackSlot>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct AttackSlot {
    cell: u32,
    frames: u32,
    life: u32,
    count: u32,
    table: Vec<f32>,
}

impl AttackSlot {
    /// Particle `p`'s record at frame `f` (0x237C28: the table's frame f, record p): x, y, z, size, clear.
    fn at(&self, f: u32, p: u32) -> [f32; 5] {
        let o = 5 * (f.min(self.life.saturating_sub(1)) * self.count + p) as usize;
        self.table.get(o..o + 5).and_then(|r| r.try_into().ok()).unwrap_or([0.0, 0.0, 0.0, 0.0, 1.0])
    }
}

impl Data {
    pub fn load(root: &Path) -> Option<Self> {
        kumite_sim::data::load(&root.join("t4/effects/effects.json")).map_err(|e| log::warn!("Tekken 4's effects: {e:#}")).ok()
    }
}

/// One particle (an object of the pool 0x1CDA3A0: +0x20 its place, +0x30 the pitch and yaw, +0x40 the scale, +0x50 its
/// offset, +0x60 its size's factor, +0x90 its speed).
#[derive(Clone, Debug, Default)]
struct Particle {
    kind: usize,
    at: Vec3,
    yaw: f32,
    scale: Vec3,
    off: Vec3,
    vel: Vec3,
    k: f32,
    k_step: f32,
    alpha: f32,
    alpha_step: f32,
    frame: f32,
    frame_step: f32,
    gravity: f32,
    size: f32,
    depth: f32,
    age: u32,
    life: u32,
    /// Below where it started it ends (the slots 0xE, 0xF, 0x14, 0x1C started above y 0: 0x23C5A0).
    floor: bool,
    /// An attacker's own (types 0 / 1): its side, its slot and its record in the batch (+0x6C).
    attack: Option<(usize, usize, u32)>,
    /// Type 2's speed: its least, its range, the phase and its step (0x238170..0x2381C0); the direction's sines.
    least: f32,
    range: f32,
    phase: f32,
    phase_step: f32,
    dir: [f32; 4],
    /// Type 5 (an emitter): its pitch, the emissions left (+0x6E, 0 for ever), the frames to the next (+0x64) and
    /// whether it waits (+0x1C).
    emitter: Option<(f32, i32, i32, bool)>,
}

/// A foot's floor effects (0x2429C4's points 0 / 1): its count (+0x60: down to -6 a frame in water, up to 6 on the
/// floor), its travel in the water (0x1CE1E00), its place a frame ago, the splash handler's frames (0x241DC8) and the
/// beach handler's (0x241FC0) last footprint.
#[derive(Clone, Copy, Debug, Default)]
struct Foot {
    count: i32,
    travel: f32,
    was: Option<Vec3>,
    splash: u32,
    print: Option<Vec3>,
}

/// The particles alive.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    pub data: Option<Data>,
    live: Vec<Particle>,
    seed: u32,
    feet: [[Foot; 2]; 2],
    /// gp-0x50BC: 0x2429C4's frames.
    frames: u32,
    /// Each side's own effect ([`Attack`]).
    pub attacks: [Option<Attack>; 2],
    /// The arena's floor mist ([`Mist`]).
    pub mist: Option<Mist>,
}

/// A layer of an arena's floor mist (a record of 0x70 bytes, ok_tekken4_converter `effects::mist`).
#[derive(Clone, Debug, Default, Deserialize)]
struct MistLayer {
    count: u32,
    period: u32,
    rgb: [i32; 3],
    alpha: i32,
    fade_in: i32,
    fade_out: i32,
    size: [i32; 2],
    speed: [i32; 3],
    speed_var: [i32; 3],
    x: [i32; 2],
    y: [i32; 2],
    z: [i32; 2],
    wave: [i32; 3],
    wave_period: u32,
    near: i32,
    far: i32,
}

/// The pack's scene extras `ps2_mist`.
#[derive(Clone, Debug, Default, Deserialize)]
struct MistData {
    slot: usize,
    step: f32,
    layers: Vec<MistLayer>,
}

/// A mist particle (0x2400A8, 4 halfwords x 4): its phase (+4), its start (+8, mm) and speed (+0x10, 1/16 mm a frame;
/// +0x16 the alpha's, 1/16 a frame).
#[derive(Clone, Copy, Debug)]
struct MistDot {
    phase: u32,
    at: [i16; 3],
    speed: [i16; 4],
}

/// An arena's floor mist (Laboratory's: 0x240AE8 at the fight's start, two layers of `count` x 8 particles), drawn by VU1
/// code 0x4D5 each frame from the frame count (gp-0x50F8): each particle lives its layer's period from its phase,
/// fading in, held, fading out, moving at its speed and waving up and down; it draws 4 sprites round it.
#[derive(Clone, Debug)]
pub struct Mist {
    data: MistData,
    /// The arena's place (m: the pack's placing root).
    place: Mat4,
    dots: Vec<Vec<MistDot>>,
    frames: u32,
}

/// A mist sprite: a rectangle on the screen (half sides in m at `pos`) of the atlas' `cell`, flipped across u / v,
/// coloured (128 = 1), blended by its alpha; `behind` the fighters (drawn before them) or before them (after).
#[derive(Clone, Copy, Debug)]
pub struct MistSprite {
    pub pos: Vec3,
    pub behind: bool,
    pub half: [f32; 2],
    pub cell: u32,
    pub flip: [bool; 2],
    pub color: [f32; 4],
}

impl Effects {
    /// The arena's floor mist (scene extras `ps2_mist`, its place `place`): 0x2400A8's particles, each from 0x1D48A8's
    /// x, y, z, the speed's three and 0x2A3178's phase.
    pub fn set_mist(&mut self, extras: &serde_json::Value, place: Mat4) {
        let Ok(data) = MistData::deserialize(extras).map_err(|e| log::warn!("Tekken 4's mist: {e}")) else { return };
        let mut dots = Vec::new();
        for l in &data.layers {
            let mut layer = Vec::new();
            // (at most 64 x 8: the VU1's packet)
            for _ in 0..l.count.min(64) * 8 {
                let range = |r: [i32; 2]| r[1] as f32 - r[0] as f32;
                let x = ((self.rand() - 0.5) * range(l.x)) as i16;
                let y = (self.rand() * range(l.y) + l.y[0] as f32) as i16;
                let z = ((self.rand() - 0.5) * range(l.z)) as i16;
                let v: [i16; 3] = std::array::from_fn(|k| ((self.rand() - 0.5) * 2.0 * l.speed_var[k] as f32 + l.speed[k] as f32) as i16);
                let fade = (l.alpha.saturating_mul(16) / l.fade_in.max(1)) as i16;
                let phase = self.rand_int() & l.period.saturating_sub(1);
                layer.push(MistDot { phase, at: [x, y, z], speed: [v[0], v[1], v[2], fade] });
            }
            dots.push(layer);
        }
        self.mist = Some(Mist { data, place, dots, frames: 0 });
    }

    /// The floor mist's sprites ([`Mist`]), of its picture slot's first frame.
    pub fn mist_sprites(&self, eye: Vec3, forward: Vec3, tan: f32, hips: &[Vec3]) -> Vec<MistSprite> {
        let (Some(m), Some(d)) = (&self.mist, &self.data) else { return Vec::new() };
        d.slots.get(m.data.slot).map_or_else(Vec::new, |s| m.sprites(eye, forward, tan, hips, s.cell))
    }
}

impl Mist {
    /// The frame count (0x240BA8: gp-0x50F8 + 1 a frame of the fight).
    pub fn step(&mut self) {
        self.frames = self.frames.wrapping_add(1);
    }

    /// The sprites, for the eye at `eye` looking along `forward` (m) with the half height `tan`, the fighters' hips at
    /// `hips` (m): VU1 0x4D5's, of the picture slot's first frame `cell`. Their Z (x 16, ftoi4) is past any of the
    /// arena's: 0x240CD0 draws them twice, those beyond the fighters' mean Z (0x240BA8: gp-0x57F4, of those between 0 and
    /// 196600; mem 39 y 0xFFFF) before the fighters, the others (0x7FFF) after them, the arena hiding none.
    /// shortcut: the fighters' Z is their hips' (+0xDAC: a point the pose projects); the guard band's clipping is the
    /// GPU's.
    fn sprites(&self, eye: Vec3, forward: Vec3, tan: f32, hips: &[Vec3], cell: u32) -> Vec<MistSprite> {
        let depth = |p: Vec3| (p - eye).dot(forward) * tekken::UNITS;
        let zs: Vec<f32> = hips.iter().map(|&h| depth(h)).filter(|&w| w > 0.0).map(|w| z_times_w(w) / w).filter(|z| (0.0..=196_600.0).contains(z)).collect();
        let fighters = if zs.is_empty() { 0.0 } else { zs.iter().sum::<f32>() / zs.len() as f32 };
        let mut out = Vec::new();
        for (l, dots) in self.data.layers.iter().zip(&self.dots) {
            let period = l.period.max(1);
            let hold = (l.period as i32).saturating_sub(l.fade_in).saturating_sub(l.fade_out);
            let lens = [l.fade_in, hold, l.fade_out];
            let (wx, wz) = (l.x[1] as f32 - l.x[0] as f32, l.z[1] as f32 - l.z[0] as f32);
            let wy = l.y[1] as f32 - l.y[0] as f32;
            let s = self.data.step;
            let off = [Vec3::new(s * wx, s * wy, 0.0), Vec3::new(0.0, 0.0, s * wz), Vec3::new(-s * wx, 0.0, 0.0), Vec3::new(0.0, -s * wy, -s * wz)];
            let wp = l.wave_period.max(4);
            let alpha_max = l.alpha as f32;
            for (i, d) in dots.iter().enumerate() {
                // (VU1's 16-bit count: the phase plus the frames)
                let t = d.phase.wrapping_add(self.frames) & 0xFFFF;
                // (the wave: |t & (P - 1) - (P - 1) / 2| - (P - 1) / 4 of P turns, its sine)
                let a = ((t & (wp - 1)) as i32 - ((wp - 1) >> 1) as i32).abs() - ((wp - 1) >> 2) as i32;
                let wave = (a as f32 * (TAU / wp as f32)).sin();
                // (its age's stages: each one's speed for its frames, then the next's: the alpha's held, then falling by
                // the alpha over the fade-out's frames)
                let mut rem = (t & (period - 1)) as i32;
                let mut v = [d.speed[0], d.speed[1], d.speed[2], d.speed[3]].map(|x| f32::from(x) / 16.0);
                let (mut at, mut alpha) = (Vec3::new(d.at[0].into(), d.at[1].into(), d.at[2].into()), 0.0);
                for (k, &len) in lens.iter().enumerate() {
                    if rem <= len {
                        break;
                    }
                    at += Vec3::new(v[0], v[1], v[2]) * len as f32;
                    alpha += v[3] * len as f32;
                    rem -= len;
                    v[3] = match k {
                        0 => 0.0,
                        1 => -alpha_max / l.fade_out.max(1) as f32,
                        _ => v[3],
                    };
                }
                at += Vec3::new(v[0], v[1], v[2]) * rem as f32;
                alpha += v[3] * rem as f32;
                // (into the box from its start: x and z on from x1 / z1 by the box's width / depth, 0x51A..0x524)
                let wrap = |p: f32, start: f32, hi: i32, w: f32| {
                    let d = hi as f32 - start;
                    p + w * (d / w).trunc() - if d < 0.0 { w } else { 0.0 }
                };
                at.x = wrap(at.x, d.at[0].into(), l.x[1], wx);
                at.z = wrap(at.z, d.at[2].into(), l.z[1], wz);
                let at = at + Vec3::new(l.wave[0] as f32, l.wave[1] as f32, l.wave[2] as f32) * wave;
                for (k, o) in off.iter().enumerate() {
                    let pos = self.place.transform_point3((at + *o) / tekken::UNITS);
                    let w = depth(pos);
                    if w <= 0.0 {
                        continue;
                    }
                    // (faded by the depth: the alpha less alpha x w / far and alpha x near / w; none below 0, 0x548)
                    let a = (alpha - alpha_max * w / l.far.max(1) as f32 - alpha_max * l.near as f32 / w).trunc();
                    if a < 0.0 {
                        continue;
                    }
                    // (VU1's ST corners turn once a particle and once a sprite from (0, 0, 1, 1): 0 both flipped, 1 u, 3 v)
                    let n = (i + k + 2) % 4;
                    let px = |size: i32| size as f32 * 800.0 / 224.0 * tan / tekken::UNITS;
                    let [r, g, b] = l.rgb.map(|c| c as f32 / 128.0);
                    out.push(MistSprite {
                        pos,
                        behind: z_times_w(w) / w < fighters,
                        half: [px(l.size[0]), px(l.size[1])],
                        cell,
                        flip: [n == 0 || n == 1, n == 0 || n == 3],
                        color: [r, g, b, a / 128.0],
                    });
                }
            }
        }
        out
    }
}

/// The fight camera's Z at w mm (its projection 0x1CCBE70: 1.31203e7 / w - 66.74), times w: 0x23B820 sizes a square
/// size x factor x Z / 4 / depth (1/16 px), so its half side is size x factor x this / (64 depth w) of the PS2's pixels.
fn z_times_w(w: f32) -> f32 {
    1.31203e7 - 66.74 * w
}

impl Effects {
    pub fn new(data: Option<Data>) -> Self {
        Self { data, seed: 0x1234_5678, ..Default::default() }
    }

    /// Side `side`'s own effect: fighter slot `slot`'s (the costume's model) from the pack at `root`.
    pub fn set_attacker(&mut self, side: usize, root: &Path, slot: usize) {
        let Some(d) = self.data.as_ref() else { return };
        let Some((f, row)) = d.fighters.get(slot).and_then(Option::as_ref).and_then(|f| Some((f, d.attackers.get(f.row)?.clone()))) else { return };
        let attack = kumite_sim::data::load::<Attack>(&root.join(&f.attack)).map_err(|e| log::warn!("Tekken 4's effect of fighter slot {slot}: {e:#}")).ok();
        if let Some(a) = self.attacks.get_mut(side) {
            *a = attack.map(|a| Attack { row, ..a });
        }
    }

    /// 0x23C978(side, at): side `side`'s own effect at `at` turned along the strike's `dir` (its x / z only), each of
    /// its slots' particles (0x23C3F0 with the row's flag 1: the slot's curves' count, their life), drawn in its colour
    /// 0x359A30 (128, 128, 128: the pictures as they are).
    pub fn attack(&mut self, side: usize, at: Vec3, dir: [i32; 3]) {
        let Some(a) = self.attacks.get(side).and_then(Option::as_ref) else { return };
        let yaw = (dir[0] as f32).atan2(dir[2] as f32);
        let mut new = Vec::new();
        for (k, slot) in a.slots.iter().enumerate().take(3) {
            for p in 0..slot.count {
                let mut q = Particle {
                    at,
                    yaw,
                    scale: Vec3::from(a.row.scale.map(|s| f32::from(s) * 0.01)),
                    size: f32::from(a.row.size),
                    depth: (f32::from(a.row.depth) * if a.row.flags & 0x10 != 0 && slot.frames == 1 { 2.0 } else { 1.0 }).max(1.0),
                    life: slot.life,
                    attack: Some((side, k, p)),
                    ..Particle::default()
                };
                Self::sample(&mut q, a);
                new.push(q);
            }
        }
        self.live.extend(new);
    }

    /// Types 0 / 1 a frame (0x237C28 / 0x237E58): the record at its age; its offset the scale x the record's place,
    /// its size's factor the record's size, its alpha the row's x (1 - clear); then age 1 on.
    fn sample(p: &mut Particle, a: &Attack) {
        let Some((_, k, i)) = p.attack else { return };
        let Some(slot) = a.slots.get(k) else { return };
        let [x, y, z, size, clear] = slot.at(p.age, i);
        p.off = p.scale * Vec3::new(x, y, z);
        p.k = size;
        p.alpha = f32::from(a.row.alpha) * (1.0 - clear);
        p.age += 1;
    }

    pub fn clear(&mut self) {
        self.live.clear();
        self.feet = Default::default();
    }

    /// 0x1D48A8: 0x2A3178's draw over its whole range (/ 2^31): 0..1.
    fn rand(&mut self) -> f32 {
        self.rand_int() as f32 / 32768.0
    }

    /// 0x2A3178.
    fn rand_int(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        self.seed >> 16 & 0x7FFF
    }

    /// 0x23CAF8(kind, at): the strike's direction `dir` (0: none) to a pitch and a yaw (the guard's kinds 5 / 6 back
    /// toward the attacker; a flat kind's (flags 0x40) yaw the record's +0x18, `turn`), then the kind's particles
    /// (0x23C3F0).
    /// shortcut: type 6 (0x239690, Mall's kind 28), flag 1's count by the picture, the picture's mirroring (flags
    /// 0x8000000 / 0x10000000) and blends 2 / 3 (taken off, multiplied) are left out.
    pub fn spawn(&mut self, kind: usize, at: Vec3, dir: [i32; 3], turn: f32) {
        let Some(mut row) = self.data.as_ref().and_then(|d| d.kinds.get(kind)).cloned() else { return };
        // (the row's rest is read with flag 2 only: 0x23C6A8; the pool's objects start cleared)
        if row.flags & 2 == 0 {
            row = Kind {
                kind: row.kind,
                rgba: row.rgba,
                slot: row.slot,
                blend: row.blend,
                flags: row.flags,
                scale: row.scale,
                alpha: row.alpha,
                depth: row.depth,
                size: row.size,
                count: row.count,
                life: row.life,
                bounds: row.bounds,
                ..Kind::default()
            };
        }
        let frames = self.data.as_ref().and_then(|d| d.slots.get(row.slot.max(0) as usize)).map_or(1, |s| s.frames.max(1));
        if !matches!(row.kind, 2..=5 | 7) {
            return;
        }
        log::debug!(target: "t4fx", "kind {kind} (type {}, slot {}) at {at} along {dir:?}", row.kind, row.slot);
        let [dx, dy, dz] = dir.map(|v| v as f32);
        let back = if (5..=6).contains(&kind) { -1.0 } else { 1.0 };
        let (pitch, yaw) = if row.flags & 0x40 != 0 { (0.0, turn) } else { ((back * dy).atan2(dx.hypot(dz)), (back * dx).atan2(back * dz)) };
        let var = |e: &mut Self, v: f32| v * ((e.rand() - 0.5) * f32::from(row.size_var) * 0.02 + 1.0);
        let slot = row.slot;
        let in_air = matches!(slot, 0xE | 0xF | 0x14 | 0x1C) && at.y > 0.0;
        for _ in 0..row.count.max(0) {
            let size = var(self, f32::from(row.size));
            let size_to = var(self, f32::from(row.size_to));
            let depth = f32::from(row.depth) * if row.flags & 0x10 != 0 && frames == 1 { 2.0 } else { 1.0 };
            let mut p = Particle {
                kind,
                at,
                yaw,
                scale: Vec3::from(row.scale.map(|s| f32::from(s) * 0.01)),
                alpha: f32::from(row.alpha),
                size,
                depth: depth.max(1.0),
                life: row.life.max(0) as u32,
                floor: in_air,
                ..Particle::default()
            };
            match row.kind {
                2 => self.sparks(&mut p, &row, pitch, frames),
                3 => self.embers(&mut p, &row, pitch, frames),
                // (its first call emits: 0x239420)
                5 => {
                    // (kept until its last emission ages it past its life: its row's life is its wait)
                    (p.emitter, p.life) = (Some((pitch, i32::from(row.bounds), 0, false)), 0);
                    self.live.push(p);
                    continue;
                }
                // (type 7: type 4's first call, 0x238D28)
                _ => self.general(&mut p, &row, pitch, frames, size_to),
            }
            p.age = 1;
            self.live.push(p);
        }
    }

    /// The arena's script starting kind `kind` at `at` (mm) along `out` (0x20D9E8: 0x23CAF8 at the record's place along
    /// its z).
    pub fn start(&mut self, kind: usize, at: Vec3, out: Vec3) {
        let d = out * 10000.0;
        self.spawn(kind, at, [d.x as i32, d.y as i32, d.z as i32], 0.0);
    }

    /// 0x242458(at): six puffs on the floor under `at`, each along its sixth of a turn (at random within it: x its
    /// cosf, z its sinf), of the arena's kind (0x197B98): Laboratory's (6) 40 within 3 m of the middle, else 41; Arena's
    /// (9) 41; the others' 39.
    pub fn dust(&mut self, at: Vec3, stage: usize) {
        for k in 0..6 {
            let (s, c) = self.sixth(k);
            let kind = match stage {
                6 if at.x * at.x + at.z * at.z < 9e6 => 40,
                6 | 9 => 41,
                _ => 39,
            };
            self.spawn(kind, at, [(c * 10000.0) as i32, 0, (s * 10000.0) as i32], 0.0);
        }
    }

    /// Sixth `k` of a turn, at random within it (0x2A3178 % 0x2AAA - 0x8000 + k x 0x2AAA): its sine and cosine.
    fn sixth(&mut self, k: i32) -> (f32, f32) {
        let a = (self.rand_int() % 0x2AAA) as i32 - 0x8000 + k * 0x2AAA;
        (f32::from(a as u16 as i16) * TAU / 65536.0).sin_cos()
    }

    /// 0x242628(at, angle): a wall hit's six puffs (kind 0x35) across the touched wall (its angle, 65536 a turn from +z
    /// toward +x), each along its sixth of a turn in the wall's plane (up, and along the wall (cos, 0, -sin)), 460 mm
    /// out from 230 mm (x the fighter's scale) under the hips `at`.
    pub fn wall(&mut self, at: Vec3, angle: u16, scale: f32) {
        let (sw, cw) = (f32::from(angle as i16) * TAU / 65536.0).sin_cos();
        for k in 0..6 {
            let (s, c) = self.sixth(k);
            let dir = Vec3::new(cw * c, s, -sw * c);
            let p = at + Vec3::new(0.0, -230.0 * scale, 0.0) + dir * 0.4 * 1150.0;
            let d = dir * 10000.0;
            self.spawn(0x35, p, [d.x as i32, d.y as i32, d.z as i32], 0.0);
        }
    }

    /// 0x2429C4 for side `side`'s feet a frame: `at` each foot (mm), the floor under it and the water's surface where
    /// it is wet ([`kumite_sim::Floor::water`]), the fighter's facing (radians), the arena's wind there and its number.
    /// In the water a foot's travel (its squared step a frame) past 7000 rings the surface (kind 11) and, on a fast step
    /// (over 6400), sprays three frames (0x241DC8: kind 29 along its way); a foot standing in water at least 30 mm deep
    /// (Beach: any) rings it every tenth frame (kinds 10). On Beach's dry sand (count over 3) a foot puffs sand on the
    /// wind (kind 47, by chance as it moves: 0x241FC0's rand x 50 < its x / z step squared + 1) and prints the sand 190 mm on from its last print (kind 46, 0x241FC0).
    /// shortcut: the feet are the posed toes, not 0x187808's points (the toe node, 110 mm up standing: within 140 mm of the floor stands for its 28 of the
    /// sole, 150 over the water for its point's reach); the hands, the hips and the head (0x2418B0's splash as a body
    /// falls in, 0x241BF8's as a limb leaves), kind 27, Underground's dust, the splash sound and the rings' wobble
    /// (0x2435C0's phase) are left out
    #[allow(clippy::too_many_arguments)]
    pub fn feet(&mut self, side: usize, at: [Vec3; 2], floor: [f32; 2], water: [Option<f32>; 2], facing: f32, wind: Vec3, stage: usize) {
        if side == 0 {
            self.frames = self.frames.wrapping_add(1);
        }
        let ring = |a: f32| if a > PI { a - TAU } else { a };
        for (p, (&at, (&floor, &water))) in at.iter().zip(floor.iter().zip(&water)).enumerate() {
            let mut f = self.feet[side][p];
            let wet = water.filter(|&w| at.y < w + 150.0);
            let near = at.y < floor + 140.0;
            f.count = if wet.is_some() {
                (f.count - 1).max(-6)
            } else if near {
                (f.count + 1).min(6)
            } else {
                f.count
            };
            // (the IK point 0x186C88 is the foot's bone a frame ago: 0x187808 keeps it there)
            let ik = f.was.unwrap_or(at);
            let step = at - ik;
            f.was = Some(at);
            let moved = step.length_squared();
            if stage == 5 && f.count > 3 {
                // (the beach handler: sand on the wind by chance as the IK point trails its bone (x, z), a print 190 mm
                // on, both at the IK point)
                if self.rand() * 50.0 < step.with_y(0.0).length_squared() + 1.0 {
                    let jitter = |e: &mut Self| (e.rand_int() & 0xFF) as f32 - 128.0;
                    let (x, z) = (ik.x + jitter(self), ik.z + jitter(self));
                    let w = Vec3::new(wind.x, 0.0, wind.z).normalize_or_zero() * 10000.0;
                    self.spawn(47, Vec3::new(x, floor + 40.0, z), [w.x as i32, 0, w.z as i32], 0.0);
                }
                if f.print.is_none() || near && f.print.is_some_and(|q| (ik - q).with_y(0.0).length_squared() > 36100.0) {
                    f.print = Some(ik);
                    let turn = self.rand() * PI;
                    self.spawn(46, Vec3::new(ik.x, floor + 30.0, ik.z), [0; 3], turn);
                }
            } else if wet.is_some() {
                f.print = None;
            }
            if let Some(w) = wet {
                let deep = !matches!(stage, 5 | 0x15) || w - floor > 30.0;
                if (self.frames + 4 * side as u32 + 2 * p as u32).is_multiple_of(10) && deep {
                    let a = self.rand() * TAU - PI;
                    self.spawn(10, Vec3::new(at.x, w, at.z), [0; 3], a);
                    let b = ring(a + self.rand() * 0.314);
                    self.spawn(10, Vec3::new(at.x, w, at.z), [0; 3], b);
                }
                if f.travel >= 0.0 {
                    f.travel += moved;
                    if f.travel >= 7000.0 {
                        f.travel = -4.9;
                        self.spawn(11, Vec3::new(at.x, w, at.z), [0; 3], ring(facing + 2.356_194_5));
                        if moved > 6400.0 {
                            f.splash = 3;
                        }
                    }
                } else {
                    f.travel += 1.0;
                }
            } else {
                f.travel = 7000.0;
            }
            if f.splash > 0 {
                // (0x241DC8: its way, sprayed back and forth by its frame)
                let n = step.with_y(0.0).normalize_or_zero() * if f.splash.is_multiple_of(2) { -3000.0 } else { 3000.0 };
                self.spawn(29, at, [n.x as i32, 10000, n.z as i32], 0.0);
                f.splash = if f.count > 3 { 0 } else { f.splash - 1 };
            }
            self.feet[side][p] = f;
        }
    }

    /// Type 4's first call (0x2386C8): the start inside the spread (a box, or a ball with flags 4), the speed in a cone
    /// about the pitch turned by the tilt (about x) and the turn (about y), scaled; the size's factor from 1 to
    /// `size_to / size`, the alpha to `alpha_to`, the frames over the life.
    fn general(&mut self, p: &mut Particle, row: &Kind, pitch: f32, frames: u32, size_to: f32) {
        let (spread, cone) = (Vec3::from(row.spread.map(f32::from)), f32::from(row.cone) * 0.02 * PI);
        p.k = 1.0;
        p.off = if row.flags & 6 == 6 {
            let (a, b, r) = ((self.rand() - 0.5) * PI, (self.rand() - 0.5) * PI, self.rand() - 0.5);
            spread * Vec3::new(b.sin() * a.cos(), a.sin(), b.cos() * a.cos()) * r
        } else {
            spread * Vec3::new(self.rand() - 0.5, self.rand() - 0.5, self.rand() - 0.5)
        } * p.scale;
        let speed = f32::from(row.speed) * 0.1;
        let a = (self.rand() - 0.5) * cone + pitch;
        let b = (self.rand() - 0.5) * cone;
        let speed = speed + (self.rand() - 0.5) * f32::from(row.speed_var) * 0.02 * speed;
        let v = Vec3::new(b.sin() * a.cos(), a.sin(), b.cos() * a.cos()) * speed;
        // (0x238960..0x238AF0: about x by the tilt, then about y by the turn)
        let (st, ct) = (f32::from(row.tilt) * 0.01 * PI).sin_cos();
        let v = Vec3::new(v.x, ct * v.y - st * v.z, st * v.y + ct * v.z);
        let (sr, cr) = (f32::from(row.turn) * 0.01 * PI).sin_cos();
        p.vel = Vec3::new(cr * v.x + sr * v.z, v.y, -sr * v.x + cr * v.z) * p.scale;
        p.life += self.rand_int() % (u32::from(row.life_var) + 1);
        let life = p.life.max(1) as f32;
        p.k_step = (size_to / p.size.max(1.0) - 1.0) / life;
        p.alpha_step = (f32::from(row.alpha_to as i16) - p.alpha) / life;
        p.frame_step = frames as f32 / life;
        p.gravity = f32::from(row.gravity) * 0.02;
    }

    /// Type 2's first call (0x238088): 0.4 of the size, a direction within 60 degrees of the strike, a speed of 13
    /// give or take 4 that eases as the phase turns a quarter over the life (0x2381A8, before 0 to 31 more frames).
    fn sparks(&mut self, p: &mut Particle, row: &Kind, pitch: f32, frames: u32) {
        p.k = 0.4;
        let a = (self.rand() - 0.5) * 2.094_396 + pitch;
        let b = (self.rand() - 0.5) * 2.094_396;
        p.dir = [a.cos(), a.sin(), b.sin(), b.cos()];
        p.least = self.rand() * 4.0;
        p.range = self.rand() * 4.0 + 13.0 - p.least;
        p.phase_step = FRAC_PI_2 / p.life.max(1) as f32;
        p.life += self.rand_int() & 0x1F;
        self.shrink(p, row, frames);
    }

    /// Type 3's first call (0x2383C0): 0.4 of the size, a start within 64 of the scale, a speed of 8 to 40 within 11
    /// degrees of the strike (an eighth of it already gone).
    fn embers(&mut self, p: &mut Particle, row: &Kind, pitch: f32, frames: u32) {
        p.k = 0.4;
        p.off = Vec3::new(self.rand() - 0.5, self.rand() - 0.5, self.rand() - 0.5) * 64.0 * p.scale;
        let a = (self.rand() - 0.5) * 0.196_349_55 + pitch;
        let b = (self.rand() - 0.5) * 0.196_349_55;
        let speed = self.rand() * 32.0 + 8.0;
        p.vel = Vec3::new(b.sin() * a.cos(), a.sin(), b.cos() * a.cos()) * speed * p.scale;
        p.off += p.vel * 0.125;
        p.life += self.rand_int() & 0x1F;
        self.shrink(p, row, frames);
    }

    /// Types 2 and 3: the size's factor to none over the life (slot 1's to half), the frames over it.
    fn shrink(&mut self, p: &mut Particle, row: &Kind, frames: u32) {
        let life = p.life.max(1) as f32;
        p.k_step = -(if row.slot == 1 { p.k * 0.5 } else { p.k }) / life;
        p.frame_step = frames as f32 / life;
    }

    /// A frame of every particle (their later calls), the dead ones gone.
    pub fn step(&mut self) {
        if let Some(m) = &mut self.mist {
            m.step();
        }
        let kinds: Vec<u8> = self.live.iter().map(|p| self.data.as_ref().and_then(|d| d.kinds.get(p.kind)).map_or(4, |k| k.kind)).collect();
        let mut emitted = Vec::new();
        for i in 0..self.live.len() {
            // (type 5, 0x239420: emits its kind along its pitch and yaw, then waits its life + 0 to its life_var frames, its
            // count of times or for ever)
            let Some((pitch, count, wait, waits)) = self.live[i].emitter else { continue };
            let Some(row) = self.data.as_ref().and_then(|d| d.kinds.get(self.live[i].kind)) else { continue };
            let (base, var, next) = (i32::from(row.life), u32::from(row.life_var), usize::from(row.next));
            let p = &self.live[i];
            if waits {
                let wait = wait - 1;
                self.live[i].emitter = Some((pitch, count, wait, wait > 0));
                continue;
            }
            let (sy, cy) = p.yaw.sin_cos();
            let (sp, cp) = pitch.sin_cos();
            let at = Vec3::new(p.at.x.trunc(), p.at.y.trunc(), p.at.z.trunc());
            emitted.push((next, at, [(sy * cp * 10000.0) as i32, (sp * 10000.0) as i32, (cy * cp * 10000.0) as i32]));
            if count > 0 && count - 1 <= 0 {
                self.live[i].age = 1;
                continue;
            }
            let wait = base + (self.rand_int() % (var + 1)) as i32;
            self.live[i].emitter = Some((pitch, count - i32::from(count > 0), wait, true));
        }
        for (p, kind) in self.live.iter_mut().zip(kinds) {
            if p.emitter.is_some() {
                continue;
            }
            if let Some((side, k, _)) = p.attack {
                // (a picture on while it shows: type 0 holds the last, type 1 starts again; 0x237D98)
                let Some(a) = self.attacks.get(side).and_then(Option::as_ref) else { continue };
                if p.age < p.life {
                    Self::sample(p, a);
                    let last = a.slots.get(k).map_or(0, |s| s.frames.saturating_sub(1)) as f32;
                    if p.alpha > 0.0 && last > 0.0 {
                        p.frame = if p.frame + 1.0 <= last {
                            p.frame + 1.0
                        } else if a.row.kind == 0 {
                            last
                        } else {
                            0.0
                        };
                    }
                } else {
                    p.age += 1;
                }
                continue;
            }
            match kind {
                2 => {
                    // (0x23828C)
                    p.phase += p.phase_step;
                    let speed = p.range * ((p.phase.cos() + 1.0) * 0.06247 + 0.5) + p.least;
                    let [ca, sa, sb, cb] = p.dir;
                    p.off += Vec3::new(sb * ca * speed, sa * speed, cb * ca * speed) * p.scale;
                    p.k += p.k_step;
                }
                3 => {
                    p.off += p.vel;
                    p.k += p.k_step;
                }
                _ => {
                    // (0x238BF8)
                    p.off += p.vel;
                    if p.floor && p.off.y < -p.gravity {
                        p.age = p.life;
                    }
                    p.k += p.k_step;
                    p.alpha = (p.alpha + p.alpha_step).clamp(0.0, 255.0);
                    p.vel.y -= p.gravity;
                }
            }
            p.frame += p.frame_step;
            p.age += 1;
        }
        self.live.retain(|p| p.age <= p.life);
        for (kind, at, dir) in emitted {
            self.spawn(kind, at, dir, 0.0);
        }
    }

    /// The particles as sprites (m): a square of the PS2's pixels on the screen, half side size x factor x Z / 4 /
    /// depth (1/16 px, the 448 rows' scale), whatever the camera's zoom: of the half height `tan` (tan of half the
    /// vertical view) at the eye `eye` (m); at the place plus the offset turned by the yaw (0x23B3D8), its picture's
    /// frame, coloured by RGBA x alpha (the GS's modulate and FIX / As, 128 = 1).
    /// Each is drawn nearer the eye by its row's `z` (0x23B970: its depth Z + 4 z, the camera's Z falling 1.31203e7 / w^2
    /// a mm at w mm).
    /// Flat ones (flags 0x40) lie on the floor turned by their yaw, their half side size x factor mm.
    /// shortcut: the PS2's square is 640 / 448 of the 4:3 picture (7 % narrower than ours).
    pub fn sprites(&self, eye: Vec3, tan: f32) -> Vec<Sprite> {
        let Some(d) = self.data.as_ref() else { return Vec::new() };
        self.live
            .iter()
            .filter_map(|p| {
                let (row, slot, sheet) = match p.attack {
                    Some((side, k, _)) => {
                        let a = self.attacks.get(side)?.as_ref()?;
                        let s = a.slots.get(k)?;
                        (&a.row, Slot { cell: s.cell, frames: s.frames }, 1 + side)
                    }
                    None if p.emitter.is_some() => return None,
                    None => {
                        let row = d.kinds.get(p.kind)?;
                        (row, d.slots.get(row.slot.max(0) as usize)?.clone(), 0)
                    }
                };
                // (type 7 at its start within 5 m of the camera (x / z): faded to none at 1.7 m, 0x239354)
                let near = (p.at - eye * tekken::UNITS).with_y(0.0).length_squared();
                let alpha = match row.kind {
                    7 if near < 2.89e6 => return None,
                    7 if near < 2.5e7 => p.alpha * (near.sqrt() - 1700.0) / 3300.0,
                    _ => p.alpha,
                };
                let (s, c) = p.yaw.sin_cos();
                let off = Vec3::new(c * p.off.x + s * p.off.z, p.off.y, -s * p.off.x + c * p.off.z);
                let pos = (p.at + off) / tekken::UNITS;
                let w = (pos - eye).length() * tekken::UNITS;
                // (the half side's pixels over the 224 rows above the middle, times the half height there)
                let half = if row.flags & 0x40 != 0 { p.size * p.k } else { (p.size * p.k * z_times_w(w) / (64.0 * p.depth)).min(4096.0 / 16.0 * w) / 224.0 * tan };
                // (the GS: the picture x the colour, 128 = 1, on the frame's bytes; added x FIX = alpha, or blended
                // by the picture's alpha x the alpha)
                let [r, g, b, _] = row.rgba.map(|v| f32::from(v) / 128.0);
                let color = [r, g, b, alpha / 128.0];
                let blend = match row.blend {
                    1 => Blend::Add,
                    2 => Blend::Sub,
                    _ => Blend::Alpha,
                };
                let frame = (p.frame.max(0.0) as u32).min(slot.frames.saturating_sub(1));
                // (an attacker's: the pictures' own colours, 0x359A30)
                let color = if p.attack.is_some() { [1.0, 1.0, 1.0, p.alpha / 128.0] } else { color };
                let nearer = 4.0 * f32::from(row.z) * w * w / 1.31203e7 / tekken::UNITS;
                (half > 0.0).then(|| Sprite {
                    pos,
                    size: 2.0 * half / tekken::UNITS,
                    cell: slot.cell + frame,
                    color,
                    blend,
                    mirror: false,
                    nearer,
                    sheet,
                    flat: (row.flags & 0x40 != 0).then_some(p.yaw),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hit's burst (kind 0: type 4, 20 frames over its 20) moves along the strike at 10 x 0.5 mm a frame and fades
    /// from 255 to 64; its sparks (kind 1: type 2) leave the point and shrink to none.
    #[test]
    fn a_hit_burst_moves_along_the_strike_and_fades() {
        let burst = Kind { kind: 4, slot: 0, blend: 1, flags: 2, scale: [50; 3], alpha: 255, depth: 400, size: 295, count: 1, life: 20, alpha_to: 64, size_to: 295, speed: 100, ..Kind::default() };
        let spark = Kind { kind: 2, slot: 3, blend: 1, flags: 0x20, scale: [300; 3], alpha: 255, depth: 400, size: 80, count: 20, life: 10, ..Kind::default() };
        let data = Data {
            picture: String::new(),
            columns: 16,
            rows: 1,
            slots: vec![Slot { cell: 0, frames: 20 }, Slot::default(), Slot::default(), Slot { cell: 20, frames: 1 }],
            kinds: vec![burst, spark],
            ..Data::default()
        };
        let mut e = Effects::new(Some(data));
        e.spawn(0, Vec3::new(0.0, 1000.0, 0.0), [100, 0, 0], 0.0);
        e.spawn(1, Vec3::new(0.0, 1000.0, 0.0), [100, 0, 0], 0.0);
        assert_eq!(e.live.len(), 21);
        for _ in 0..10 {
            e.step();
        }
        let burst = &e.live[0];
        assert!((burst.off.z - 50.0).abs() < 1e-3 && burst.off.x.abs() < 1e-3, "{:?}", burst.off);
        let on = |p: &Particle| {
            let (s, c) = p.yaw.sin_cos();
            c * p.off.x + s * p.off.z
        };
        assert!((on(burst) - 50.0).abs() < 1e-3, "along +x");
        assert!((burst.alpha - (255.0 - 191.0 * 10.0 / 20.0)).abs() < 0.5);
        assert_eq!(burst.frame as u32, 10);
        assert!(e.live[1..].iter().all(|p| on(p) > 0.0 && p.k < 0.4));
        // (the burst's square: 295 x 1 x Z / 4 / 400 of the 224 rows; on a camera zoomed in twice, twice as large)
        let eye = Vec3::new(0.0, 1.0, 3.0);
        let k = e.live[0].k;
        let half = |tan: f32| e.sprites(eye, tan)[0].size * 0.5 * tekken::UNITS;
        let w = (e.sprites(eye, 1.0)[0].pos - eye).length() * tekken::UNITS;
        let px = 295.0 * k * (1.31203e7 / w - 66.74) / 64.0 / 400.0;
        assert!((half(224.0 / 640.49) - px * w / 640.49).abs() < 0.01, "{} {}", half(224.0 / 640.49), px * w / 640.49);
        assert!((half(112.0 / 640.49) * 2.0 - half(224.0 / 640.49)).abs() < 0.01);
        for _ in 0..60 {
            e.step();
        }
        assert!(e.live.is_empty());
    }

    /// An attacker's own effect (0x23C978, type 0): each particle samples its record a frame (offset by the row's
    /// scale, turned along the strike), its picture held at the last, alpha the row's x (1 - clear); gone after its life.
    #[test]
    fn an_attackers_effect_follows_its_curves() {
        let row = Kind { kind: 0, slot: 0x21, blend: 1, flags: 0x81, scale: [150; 3], alpha: 128, depth: 800, size: 128, ..Kind::default() };
        let table = vec![
            0.0, 0.0, 10.0, 5.0, 0.5, /* p1 */ 0.0, 0.0, 0.0, 1.0, 1.0, //
            0.0, 0.0, 20.0, 4.0, 0.0, /* p1 */ 0.0, 0.0, 0.0, 1.0, 1.0, //
            0.0, 0.0, 30.0, 3.0, 0.25, /* p1 */ 0.0, 0.0, 0.0, 1.0, 1.0,
        ];
        let attack = Attack { row, picture: String::new(), columns: 16, rows: 1, slots: vec![AttackSlot { cell: 0, frames: 2, life: 3, count: 2, table }] };
        let mut e = Effects::new(Some(Data::default()));
        e.attacks[1] = Some(attack);
        e.attack(1, Vec3::new(0.0, 1000.0, 0.0), [100, 0, 0]);
        assert_eq!(e.live.len(), 2);
        let along = |e: &Effects| {
            let p = &e.live[0];
            let (s, c) = p.yaw.sin_cos();
            (c * p.off.x + s * p.off.z, p.k, p.alpha, p.frame)
        };
        assert_eq!(along(&e), (15.0, 5.0, 64.0, 0.0));
        e.step();
        assert_eq!(along(&e), (30.0, 4.0, 128.0, 1.0));
        e.step();
        assert_eq!(along(&e), (45.0, 3.0, 96.0, 1.0));
        e.step();
        assert!(e.live.is_empty());
        e.attack(0, Vec3::ZERO, [0, 0, 1]);
        assert!(e.live.is_empty(), "side 0 has none");
    }

    /// 0x242458's six puffs: Laboratory's water near the middle, its dust past 3 m, the others' 39.
    #[test]
    fn the_dust_takes_the_arenas_kind() {
        let row = |slot| Kind { kind: 4, slot, flags: 6, scale: [1000, 500, 1000], alpha: 128, depth: 200, size: 205, count: 2, life: 15, ..Kind::default() };
        let data = Data {
            picture: String::new(),
            columns: 1,
            rows: 1,
            slots: vec![Slot { cell: 0, frames: 1 }; 3],
            kinds: [vec![Kind::default(); 39], vec![row(0), row(1), row(2)]].concat(),
            ..Data::default()
        };
        let mut e = Effects::new(Some(data));
        for (at, stage, kind) in [(Vec3::ZERO, 6, 40), (Vec3::new(3500.0, 0.0, 0.0), 6, 41), (Vec3::ZERO, 9, 41), (Vec3::ZERO, 5, 39)] {
            e.clear();
            e.dust(at, stage);
            assert_eq!(e.live.len(), 12);
            assert!(e.live.iter().all(|p| p.kind == kind), "stage {stage}");
        }
    }

    /// A wall hit's puffs (0x242628) start 460 mm about a point 230 mm under the hips in the wall's plane: a wall facing
    /// +z (angle 0) leaves their z alone.
    #[test]
    fn a_wall_hits_puffs_fan_across_the_wall() {
        let row = Kind { kind: 4, slot: 0, flags: 6, scale: [1000, 500, 1000], alpha: 70, depth: 200, size: 205, count: 2, life: 15, ..Kind::default() };
        let data = Data { picture: String::new(), columns: 1, rows: 1, slots: vec![Slot { cell: 0, frames: 1 }], kinds: [vec![Kind::default(); 0x35], vec![row]].concat(), ..Data::default() };
        let mut e = Effects::new(Some(data));
        e.wall(Vec3::new(0.0, 1000.0, 0.0), 0, 1.0);
        assert_eq!(e.live.len(), 12);
        for p in &e.live {
            assert!((p.at - Vec3::new(0.0, 770.0, 0.0)).length() > 459.0 && (p.at - Vec3::new(0.0, 770.0, 0.0)).length() < 461.0, "{}", p.at);
            assert!(p.at.z.abs() < 1e-3, "{}", p.at);
        }
    }

    /// Laboratory's vents (PCSX2 t4fx15 lab_mist): emitter 49 starts a burst of 33 at once, which emits a puff of 22
    /// (type 7) every third frame 80 times, out of the vent and down by the tilt; none drawn within 1.7 m of the camera.
    #[test]
    fn a_vent_bursts_eighty_puffs_out_and_down() {
        let emitter = |life, bounds, next| Kind { kind: 5, flags: 2, scale: [100; 3], count: 1, life, bounds, life_var: if next == 33 { 255 } else { 0 }, next, ..Kind::default() };
        let puff = Kind {
            kind: 7,
            slot: 0,
            flags: 0xA,
            scale: [100; 3],
            rgba: [134, 147, 240, 0],
            alpha: 180,
            depth: 200,
            size: 300,
            z: 40,
            count: 1,
            life: 110,
            gravity: 11,
            alpha_to: 20,
            size_to: 300,
            speed: 150,
            speed_var: 60,
            tilt: 18,
            cone: 5,
            life_var: 20,
            size_var: 20,
            ..Kind::default()
        };
        let mut kinds = vec![Kind::default(); 50];
        (kinds[22], kinds[33], kinds[49]) = (puff, emitter(2, 80, 22), emitter(360, 0, 33));
        let mut e = Effects::new(Some(Data { picture: String::new(), columns: 1, rows: 1, slots: vec![Slot { cell: 0, frames: 1 }], kinds, ..Data::default() }));
        let vent = Vec3::new(4975.0, 2398.0, 5252.0);
        e.start(49, vent, Vec3::NEG_X);
        let bursts = |e: &Effects| e.live.iter().filter(|p| p.kind == 33).count();
        let mut puffs = 0;
        for f in 1..=240 {
            e.step();
            puffs += e.live.iter().filter(|p| p.kind == 22 && p.age == 1).count();
            assert_eq!(bursts(&e), usize::from(f < 239), "frame {f}");
        }
        assert_eq!(puffs, 80);
        let eye = Vec3::new(0.0, 1.5, 5.0);
        let drawn = e.sprites(eye, 0.5);
        assert!(!drawn.is_empty() && drawn.iter().all(|s| s.pos.x * 1000.0 < vent.x && s.pos.y * 1000.0 < vent.y), "out of the vent, down");
        assert!(e.sprites(vent / 1000.0, 0.5).is_empty(), "faded near the camera");
    }

    /// Laboratory's mist (VU1 0x4D5): a particle 5 m before the eye fades in by 11/16 a frame, its sprites by the depth
    /// (alpha x w / 30000 and x 1250 / w less), the nearest one (2.6 m) gone below 0; held at 88, then falling by 90/128.
    #[test]
    fn a_mist_particle_fades_in_holds_and_fades_out() {
        let layer = MistLayer {
            count: 1,
            period: 512,
            rgb: [180, 210, 255],
            alpha: 90,
            fade_in: 128,
            fade_out: 128,
            size: [900, 450],
            x: [-3500, 3500],
            z: [-8000, 4000],
            wave_period: 128,
            near: 1250,
            far: 30000,
            ..MistLayer::default()
        };
        let dot = MistDot { phase: 0, at: [0, 0, -5000], speed: [0, 0, 0, 11] };
        let mut m = Mist { data: MistData { slot: 13, step: 0.2, layers: vec![layer] }, place: Mat4::IDENTITY, dots: vec![vec![dot]], frames: 64 };
        let alphas = |m: &Mist| m.sprites(Vec3::ZERO, Vec3::NEG_Z, 0.5, &[], 0).iter().map(|s| (s.color[3] * 128.0).round() as i32).collect::<Vec<_>>();
        assert_eq!(alphas(&m), [6, 6, 6]);
        let s = m.sprites(Vec3::ZERO, Vec3::NEG_Z, 0.5, &[], 0);
        assert_eq!((s[0].pos, s[0].flip, s[1].flip, s[2].flip), (Vec3::new(1.4, 0.0, -5.0), [false, false], [true, true], [true, false]));
        assert!((s[0].half[0] - 900.0 * 800.0 / 224.0 * 0.5 / 1000.0).abs() < 1e-6 && s[0].half[1] * 2.0 == s[0].half[0]);
        m.frames = 300;
        assert_eq!(alphas(&m), [50, 36, 50, 50]);
        m.frames = 448;
        assert_eq!(alphas(&m)[0], 5);
    }
}
