//! Shallow-water height field from Evolution's calc_wave2 / add_wave2.
//! Simulation runs once per game tick, independent of rendering frequency.
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct Contact {
    pub joint: String,
    pub radius: f32,
}

#[derive(Clone, Deserialize)]
pub struct Parameters {
    pub contacts: Vec<Contact>,
    pub size: usize,
    pub origin: f32,
    pub step: f32,
    pub height: f32,
    pub damping: f32,
    pub courant: f32,
    pub impulse_radius: f32,
    pub impulse_depth: f32,
}

pub struct Water {
    pub parameters: Parameters,
    previous: Vec<f32>,
    current: Vec<f32>,
    next: Vec<f32>,
    pub heights: Vec<f32>,
}

impl Water {
    pub fn load(root: &std::path::Path) -> Result<Option<Self>> {
        let path = root.join("gameplay/dynamic_lights.json");
        if !kumite_fs::exists(&path) {
            return Ok(None);
        }
        let data: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&path)?)?;
        if data["water"].is_null() {
            return Ok(None);
        }
        Self::new(serde_json::from_value(data["water"].clone())?).map(Some)
    }

    pub fn new(parameters: Parameters) -> Result<Self> {
        let p = &parameters;
        ensure!((3..=128).contains(&p.size), "invalid water grid");
        ensure!([p.origin, p.step, p.height, p.damping, p.courant, p.impulse_radius, p.impulse_depth].iter().all(|v| v.is_finite()), "invalid water parameter");
        ensure!(
            p.step > 0.0
                && p.step <= 1.0
                && p.origin.abs() < 1000.0
                && p.height.abs() < 1000.0
                && (0.0..=1.0).contains(&p.damping)
                && (0.0..=0.5).contains(&p.courant)
                && p.impulse_radius > 0.0
                && p.impulse_radius <= 1.0
                && p.impulse_depth.abs() <= 1.0,
            "invalid water bounds"
        );
        ensure!(p.contacts.len() <= 32 && p.contacts.iter().all(|c| c.radius.is_finite() && (0.0..=1.0).contains(&c.radius)), "invalid water contacts");
        let n = p.size * p.size;
        let mut water = Self { parameters, previous: vec![0.0; n], current: vec![0.0; n], next: vec![0.0; n], heights: vec![0.0; n] };
        for v in [0.0, 1.0, -2.0] {
            water.disturb(v, v);
        }
        Ok(water)
    }

    pub fn disturb(&mut self, x: f32, z: f32) {
        if !x.is_finite() || !z.is_finite() {
            return;
        }
        let p = &self.parameters;
        let span = p.step * (p.size - 1) as f32;
        let index = |v: f32| ((v - p.origin) / span * p.size as f32).round_ties_even() as i32;
        let r = p.impulse_radius * 0.5;
        let range = |v: f32| index(v - r).max(1)..=index(v + r).min(p.size as i32 - 2);
        for iz in range(z) {
            for ix in range(x) {
                // add_wave2 addresses impulses on a size-wide grid; the
                // display vertices use size-1 intervals (as in the retail code).
                let dx = ix as f32 / p.size as f32 * span + p.origin - x;
                let dz = iz as f32 / p.size as f32 * span + p.origin - z;
                let angle = dx.hypot(dz) / (2.0f32.sqrt() * p.impulse_radius) * std::f32::consts::FRAC_PI_2;
                let h = p.impulse_depth * libm::cosf(angle);
                let i = iz as usize * p.size + ix as usize;
                self.previous[i] = h;
                self.current[i] = h;
            }
        }
    }

    pub fn step(&mut self) {
        let n = self.parameters.size;
        let c = self.parameters.courant.powi(2);
        for z in 1..n - 1 {
            for x in 1..n - 1 {
                let i = z * n + x;
                let h = c * (self.current[i - 1] + self.current[i + 1] + self.current[i - n] + self.current[i + n]) + (2.0 - 4.0 * c) * self.current[i] - self.previous[i];
                self.heights[i] = h;
                self.next[i] = h * self.parameters.damping;
            }
        }
        std::mem::swap(&mut self.previous, &mut self.current);
        std::mem::swap(&mut self.current, &mut self.next);
    }
}
