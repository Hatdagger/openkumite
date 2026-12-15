//! Tekken 4's arena wind as the PS2 blows it: up to three sources per arena (the pack's `t4/wind.json`, 0x1B2258 from
//! table 0x30B5D0), each a Lorenz system (0x1B1D38) sampled once a frame into a ring of 1024 (0x1B1DC8) that travels
//! across the arena along the source's way: a place reads the sample its distance from the source's line, a sample per
//! `period` mm, back from the newest (0x1B1EF0). A fighter's wind (+0x660, 0x1B0DE0) is their sum at its +0x14, times
//! its share +0x670; its attachments and cloth take it. Drawing only, nothing feeds the rules.
//! The Lorenz steps run on the EE's FPU as PCSX2 does (`t4ee`): the system is chaotic, plain f32 leaves PCSX2's
//! trajectory within 2-13 steps.

use glam::Vec3;
use serde::Deserialize;
use std::path::Path;

/// A record of 0x30B5D0 (ok_tekken4_converter `effects::wind`).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Record {
    pub mode: i32,
    pub period: f32,
    pub strength: f32,
    pub way: [f32; 4],
}

/// A source (0x35A7F0 + 0x1060 k).
#[derive(Clone, Debug)]
pub struct Source {
    /// +0x10: the way, its x / z made a unit.
    way: [f32; 3],
    /// +0x20 / +0x28: a point of the line the wave starts from; +0x38 its slope (z over x, across the way).
    a: f32,
    c: f32,
    slope: f32,
    /// +0x30, +0x3C (1 / +8, the period).
    strength: f32,
    per_mm: f32,
    /// +0x40: steps a frame.
    mode: i32,
    /// +4 the steps so far, +0x44 the ring's next, +0x48.. the Lorenz x, y, z, +0x5C the ring.
    pub steps: u32,
    pub at: usize,
    pub xyz: [f32; 3],
    ring: Box<[f32; 1024]>,
}

impl Source {
    /// 0x1B1FE8 (`period` f22, `strength` f23); None for a way with no x or z (the PS2 makes none).
    fn new(r: &Record) -> Option<Self> {
        let [x, _, z, _] = r.way;
        if x == 0.0 || z == 0.0 || r.mode == 0 {
            return None;
        }
        let a = (1e8 / (x * x / (z * z) + 1.0)).sqrt();
        let c = z / x * a;
        // (0x1D51A8: x / z by the VU's 1 / length)
        let q = 1.0 / (x * x + z * z).sqrt();
        let way = [x * q, r.way[1] * q, z * q];
        let slope = -1.0 / (way[2] / way[0]);
        let mut s = Self { way, a, c, slope, strength: r.strength, per_mm: 1.0 / r.period, mode: r.mode, steps: 0, at: 0, xyz: [1.0; 3], ring: Box::new([0.0; 1024]) };
        // (0x1B21DC: a wrap of the ring 0x400 times over)
        for _ in 0..1024 * 1024 {
            s.step();
        }
        Some(s)
    }

    /// 0x1B1D38: a Euler step of Lorenz's system (10, 28, 8 / 3, dt 0.01), its new x as (x + 40) / 80, in its order.
    fn lorenz(&mut self) -> f32 {
        use crate::tekken::t4::ee::{add, mul, sub};
        let [x, y, z] = self.xyz;
        let dt = 0.01_f32;
        let nx = add(x, mul(mul(sub(y, x), 10.0), dt));
        let nz = add(z, mul(sub(mul(x, y), mul(z, 8.0 / 3.0)), dt));
        self.xyz = [nx, add(y, mul(sub(mul(x, sub(28.0, z)), y), dt)), nz];
        add(nx, 40.0) / 80.0
    }

    /// 0x1B1DC8 (modes above 0: that many Lorenz steps, the last one's sample).
    /// shortcut: modes below 0 (a step every -mode frames, eased between) are left out: every arena's are 1.
    fn step(&mut self) {
        self.steps += 1;
        let mut v = 0.0;
        for _ in 0..self.mode.max(0) {
            v = self.lorenz();
        }
        self.ring[self.at] = v;
        self.at = (self.at + 1) % 1024;
    }

    /// 0x1B1EF0: the wind at (x, z): its distance from the line, a sample per period, the way times the strength.
    fn at_place(&self, x: f32, z: f32) -> [f32; 3] {
        let m = self.slope;
        let d = (m * self.a - self.c + (-m * x + z)).abs();
        let i = (d / (m * m + 1.0).sqrt() * self.per_mm) as i32 + self.at as i32;
        let s = self.strength * self.ring[i.rem_euclid(1024) as usize];
        self.way.map(|w| w * s)
    }
}

/// The arena's sources.
#[derive(Clone, Debug, Default)]
pub struct Wind {
    pub sources: Vec<Source>,
}

impl Wind {
    /// The pack's sources of arena `stage` (none if the pack has no wind).
    pub fn load(root: &Path, stage: usize) -> Self {
        let all: Vec<Vec<Record>> = kumite_sim::data::load(&root.join("t4/wind.json")).map_err(|e| log::warn!("Tekken 4's wind: {e:#}")).unwrap_or_default();
        Self::new(all.get(stage).map_or(&[][..], Vec::as_slice))
    }

    pub fn new(records: &[Record]) -> Self {
        Self { sources: records.iter().take(3).filter_map(Source::new).collect() }
    }

    /// 0x1B2328: a frame.
    pub fn step(&mut self) {
        for s in &mut self.sources {
            s.step();
        }
    }

    /// 0x1B2390 then 0x1B0DEC: the wind at a fighter's +0x14 (x, z, mm), times its share +0x670.
    pub fn at(&self, x: f32, z: f32, share: f32) -> Vec3 {
        self.sources.iter().map(|s| Vec3::from(s.at_place(x, z))).sum::<Vec3>() * share
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `OK_T4_WIND_DUMP=<t4fx4_s/re/wdump.py's json>`: PCSX2's sources (their samples, ring index, Lorenz x, y, z) give
    /// each fighter PCSX2's wind +0x660 at its +0x14, and their next step PCSX2's next sample.
    #[test]
    fn the_wind_blows_as_pcsx2() {
        let Ok(dump) = std::env::var("OK_T4_WIND_DUMP") else { return };
        let d: serde_json::Value = serde_json::from_slice(&std::fs::read(dump).unwrap()).unwrap();
        let recs: Vec<Record> = serde_json::from_value(d["records"].clone()).unwrap();
        let mut w = Wind::new(&recs);
        let word = |v: &serde_json::Value| v.as_u64().unwrap() as u32;
        let f = |v: &serde_json::Value| f32::from_bits(word(v));
        let snap = &d["b"];
        for (k, s) in w.sources.iter_mut().enumerate() {
            let src = &snap["src"][k];
            (s.at, s.steps) = (word(&src[0x44 / 4]) as usize, word(&src[1]));
            s.xyz = [0x48, 0x4C, 0x50].map(|o| f(&src[o / 4]));
            for i in 0..1024 {
                s.ring[i] = f(&src[0x5C / 4 + i]);
            }
        }
        for (k, p) in snap["fighters"].as_array().unwrap().iter().enumerate() {
            let at = p["p14"].as_array().unwrap();
            let ours = w.at(f(&at[0]), f(&at[2]), f(&p["s670"]));
            let ps2 = Vec3::new(f(&p["w660"][0]), f(&p["w660"][1]), f(&p["w660"][2]));
            assert!((ours - ps2).length() < 1e-4 * ps2.length().max(1.0), "fighter {k}: {ours} / PCSX2 {ps2}");
        }
        // (from the earlier snapshot every step to the later one: the PS2's samples to the bit)
        for (k, s) in w.sources.iter_mut().enumerate() {
            let a = &d["a"]["src"][k];
            (s.at, s.steps) = (word(&a[0x44 / 4]) as usize, word(&a[1]));
            s.xyz = [0x48, 0x4C, 0x50].map(|o| f(&a[o / 4]));
            let start = s.at;
            while s.steps < word(&snap["src"][k][1]) {
                s.step();
            }
            for i in (0..1024).map(|i| (start + i) % 1024).take_while(|&i| i != s.at) {
                assert_eq!(s.ring[i].to_bits(), word(&snap["src"][k][0x5C / 4 + i]), "source {k}, ring {i}");
            }
            assert_eq!(s.xyz.map(f32::to_bits), [0x48, 0x4C, 0x50].map(|o| word(&snap["src"][k][o / 4])), "source {k}");
        }
    }
}
