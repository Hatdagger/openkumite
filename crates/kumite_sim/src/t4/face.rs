//! T4's expression player (PAL 0x1B1138, 0x1B12C0, 0x183B88).
use serde::Deserialize;

/// Facial banks exported independently of the 23-track body motion.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Data {
    pub common: Option<Bank>,
    pub own: Option<Bank>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Bank {
    pub types: Vec<u8>,
    pub clips: Vec<Vec<Vec<[f32; 4]>>>,
}
impl Data {
    fn bank(&self, motion: u16) -> Option<&Bank> {
        if motion & 0x4000 != 0 {
            self.own.as_ref()
        } else {
            self.common.as_ref()
        }
    }
}

/// Face tracks map to these file bones (PAL table 0x2DB250, game indices minus one).
pub const BONES: [usize; 38] = [84, 84, 99, 108, 97, 106, 100, 109, 98, 107, 96, 105, 94, 103, 93, 102, 92, 101, 92, 101, 91, 95, 104, 91, 95, 104, 86, 88, 86, 88, 85, 87, 85, 87, 89, 90, 89, 90];

/// Included in fighter snapshots so replays restore the exact expression.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub motion: u16,
    pub frame: f32,
    pub tracks: [[f32; 4]; 38],
    pub types: [u8; 38],
    blend: u16,
    /// The blink's wait (+0x2D2).
    pub blink: i16,
    random: u32,
    /// The game's rand() lent while TEKKEN FORCE steps this fighter (0x1B10F0 / 0x1B1138 / 0x1B12C0 draw the blink's
    /// wait +0x2D2 from it); none: its own (VS, not ported yet).
    pub rand: Option<super::cpu::Rand>,
}
impl Default for Face {
    fn default() -> Self {
        Self { motion: 0, frame: 1.0, tracks: [[0.0, 0.0, 0.0, 1.0]; 38], types: [0; 38], blend: 0, blink: 30, random: 1, rand: None }
    }
}
impl Face {
    pub(super) fn new(data: &Data, seed: u32) -> Self {
        let mut face = Self { random: seed.wrapping_add(1), ..Self::default() };
        face.blink = face.interval();
        face.sample(data);
        face
    }
    fn interval(&mut self) -> i16 {
        if let Some(r) = self.rand.as_mut() {
            return (r.rand() % 60) as i16;
        }
        // Independent visual RNG: blinking must not change CPU or move selection.
        self.random = self.random.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.random % 60) as i16
    }
    /// The fighter's start as TEKKEN FORCE places one (0x19A3E0): the eyes open (0x1B10F0: the blink's wait from
    /// rand()) and one draw unused (0x19A058).
    pub(super) fn place(&mut self, rand: &mut super::cpu::Rand) {
        (self.motion, self.frame, self.blend, self.blink) = (0, 1.0, 0, (rand.rand() % 60) as i16);
        rand.rand();
    }
    pub(super) fn command(&mut self, command: u16, p: u16) {
        if command == 0xb7 {
            (self.motion, self.frame, self.blend) = (0, f32::from(p >> 8), p & 0xff);
        } else {
            (self.motion, self.frame, self.blend) = (p, 0.0, 2);
        }
    }
    pub(super) fn enter(&mut self, flags: u32, class: u32) {
        let frame = if flags & 0x20 != 0 {
            3.0
        } else if class & 4 != 0 && flags & 0x2000_0000 == 0 {
            4.0
        } else {
            1.0
        };
        if self.motion == 0 && (self.frame == frame || frame == 1.0 && self.frame == 2.0) {
            return;
        }
        (self.motion, self.frame, self.blend) = (0, frame, 4);
        if frame == 1.0 {
            self.blink = self.interval();
        }
    }
    pub(super) fn step(&mut self, data: &Data, rate: f32) {
        if self.motion != 0 {
            self.frame += rate;
        }
        let len = data.bank(self.motion).and_then(|b| b.clips.get(usize::from(self.motion & 0x3fff))).map_or(0, Vec::len);
        if len == 0 {
            self.types.fill(0);
            return;
        }
        if self.frame > len as f32 {
            (self.motion, self.frame, self.blend) = (0, 1.0, 3);
            self.blink = self.interval();
        }
        self.blend = self.blend.saturating_sub(1);
        if self.motion == 0 && (self.frame == 1.0 || self.frame == 2.0) {
            self.blink -= 1;
            if self.blink < 0 {
                if self.frame == 1.0 {
                    self.frame = 2.0;
                    self.blink = 3;
                    self.blend = 3;
                } else {
                    self.frame = 1.0;
                    self.blink = self.interval();
                    self.blend = 0;
                }
            }
        }
        self.sample(data);
    }
    fn sample(&mut self, data: &Data) {
        let Some(bank) = data.bank(self.motion) else {
            self.types.fill(0);
            return;
        };
        let Some(clip) = bank.clips.get(usize::from(self.motion & 0x3fff)) else {
            self.types.fill(0);
            return;
        };
        let index = self.frame.max(0.0) as usize;
        let Some(a) = clip.get(index.min(clip.len().saturating_sub(1))) else { return };
        let b = clip.get(index.saturating_add(1)).unwrap_or(a);
        let fraction = self.frame.fract();
        let weight = if self.blend == 0 { 1.0 } else { 1.0 / f32::from(self.blend) };
        for (((dst, ty), &kind), (a, b)) in self.tracks.iter_mut().zip(&mut self.types).zip(&bank.types).zip(a.iter().zip(b)) {
            let interpolate = |a, b, t| if (5..=8).contains(&kind) { super::slerp_q(a, b, t) } else { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) };
            let goal = interpolate(*a, *b, fraction);
            *dst = interpolate(*dst, goal, if *ty == 0 { 1.0 } else { weight });
            *ty = kind;
        }
    }
}
