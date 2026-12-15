//! Stage event controllers reconstructed from Evolution's retail routines.
use super::lighting::{Environment, LocalLight};
use anyhow::{ensure, Result};
use glam::Vec3;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Placement {
    pub group: u32,
    pub angles: [i16; 3],
    pub scale: [f32; 3],
    pub position: [f32; 3],
}
#[derive(Deserialize)]
pub struct ThunderVariant {
    pub sky: u32,
    pub channel: usize,
    pub bolts: Vec<Placement>,
}
#[derive(Deserialize)]
pub struct ThunderData {
    pub base_sky: u32,
    pub initial_variant: usize,
    pub variants: Vec<ThunderVariant>,
    pub afterimages: Vec<u32>,
    #[serde(default)]
    pub statues: Vec<u32>,
}

pub struct Thunder {
    pub data: ThunderData,
    pub variant: usize,
    pub sky: u32,
    pub age: u32,
    pub light: LocalLight,
    duration: u32,
    random: u32,
}
impl Thunder {
    pub fn load(root: &std::path::Path) -> Result<Option<Self>> {
        let p = root.join("gameplay/dynamic_lights.json");
        if !kumite_fs::exists(&p) {
            return Ok(None);
        }
        let v: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&p)?)?;
        if v["rome"].is_null() {
            return Ok(None);
        }
        let data: ThunderData = serde_json::from_value(v["rome"].clone())?;
        ensure!(data.variants.len() == 8 && data.initial_variant < 8 && data.afterimages.len() <= 512 && data.statues.len() <= 14, "invalid Rome thunder data");
        for variant in &data.variants {
            ensure!(variant.channel < 4 && variant.bolts.len() <= 4, "invalid thunder variant");
            for b in &variant.bolts {
                ensure!(b.scale.iter().chain(&b.position).all(|x| x.is_finite() && x.abs() < 10000.0), "invalid thunder placement");
            }
        }
        let mut t = Self {
            variant: data.initial_variant,
            sky: data.base_sky,
            data,
            age: 0,
            duration: 60,
            random: 1,
            light: LocalLight { position: Vec3::ZERO, direction: Vec3::ZERO, color: Vec3::ZERO, spot: false },
        };
        t.duration = 60 + t.rand() % 60;
        Ok(Some(t))
    }
    fn rand(&mut self) -> u32 {
        // efc_i_rand; independent seed until the shared effect RNG is ported.
        self.random = self.random.wrapping_mul(1103515245).wrapping_add(12345);
        (self.random >> 16) & 0x7fff
    }
    pub fn step(&mut self, env: &Environment) {
        if self.age >= self.duration {
            self.variant = (self.rand() % 8) as usize;
            self.duration = 60 + self.rand() % 60;
            self.age = 0;
        }
        let brightness = self.light.color.x * 20.0;
        self.sky = if brightness > 1.0 && self.rand() % (brightness as u32).max(1) >= 5 { self.data.variants[self.variant].sky } else { self.data.base_sky };
        self.age += 1;
        self.light = env.programs[4].sample(self.age as u64)[self.data.variants[self.variant].channel];
    }
    pub fn bolts(&self) -> impl Iterator<Item = (&Placement, u32)> {
        let after = self.age.checked_sub(4).filter(|i| *i > 0).and_then(|i| self.data.afterimages.get(i as usize)).copied();
        self.data.variants[self.variant].bolts.iter().flat_map(move |p| [((3..6).contains(&self.age)).then_some((p, p.group)), after.map(|g| (p, g))].into_iter().flatten())
    }
}
