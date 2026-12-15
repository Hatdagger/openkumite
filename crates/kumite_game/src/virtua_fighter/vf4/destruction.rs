//! Authored EP motion playback and Rome's camera-selected destruction events.
use super::data::Motion;
use anyhow::{ensure, Result};
use glam::{Mat4, Vec3};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct MotionObject {
    pub motion: usize,
    pub groups: Vec<i32>,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub mask: u32,
    #[serde(default)]
    pub skip: Vec<usize>,
}

/// The 33-node effect rig at 0x55f7b0: all 32 pieces are children of root 0.
/// This deliberately does not apply the humanoid's IK/mirroring evaluator.
pub fn matrices(motion: &Motion, frame: f32) -> Vec<Mat4> {
    let local = |i: usize| {
        let c: [f32; 6] = std::array::from_fn(|axis| motion.ch.nodes.get(i).and_then(|n| n[axis].as_deref()).map_or(0.0, |keys| ok_vf4_converter::rig::eval_keys(keys, frame)));
        Mat4::from_translation(Vec3::new(c[0], c[1], c[2])) * Mat4::from_cols_array(&ok_vf4_converter::rig::euler([c[3], c[4], c[5]]))
    };
    let root = local(0);
    (1..=32).map(|i| root * local(i)).collect()
}

#[derive(Deserialize)]
pub struct Sequence {
    pub flags: u8,
    pub start: u32,
    pub length: u32,
    pub group: u32,
    pub half_speed: bool,
    pub angles: [i16; 3],
    pub scale: [f32; 3],
    pub position: [f32; 3],
}
impl Sequence {
    pub fn group_at(&self, age: u32) -> Option<u32> {
        let frame = age.checked_sub(self.start)?;
        (frame < self.length).then_some(self.group + frame / if self.half_speed { 2 } else { 1 })
    }
    pub fn transform(&self, eye: Vec3) -> Mat4 {
        let p = Vec3::from(self.position);
        let a = self.angles.map(|v| v as f32 * std::f32::consts::TAU / 65536.0);
        let rotation = if self.flags & 2 != 0 {
            Mat4::from_rotation_z(a[2]) * Mat4::from_rotation_y(a[1]) * Mat4::from_rotation_x(a[0])
        } else if self.flags & 4 != 0 {
            // Camera-facing authored explosion/smoke planes.
            let z = (eye - p).normalize_or(Vec3::Z);
            let x = Vec3::Y.cross(z).normalize_or(Vec3::X);
            Mat4::from_cols(x.extend(0.0), z.cross(x).extend(0.0), z.extend(0.0), glam::Vec4::W)
        } else {
            Mat4::IDENTITY
        };
        Mat4::from_translation(p) * rotation * Mat4::from_scale(if self.flags & 1 != 0 { self.scale.into() } else { Vec3::ONE })
    }
}

#[derive(Deserialize)]
pub struct Statue {
    pub duration: u32,
    pub position: [f32; 2],
    pub mask: u32,
    pub intact: u32,
    pub broken: u32,
    pub sequences: Vec<Sequence>,
}

pub struct Statues {
    pub data: Vec<Statue>,
    pub motions: Vec<MotionObject>,
    pub active: Option<(usize, u32)>,
    pub broken: Vec<bool>,
    armed: bool,
    round: i32,
}
impl Statues {
    pub fn load(value: &serde_json::Value) -> Result<Option<Self>> {
        if value["destruction"].is_null() {
            return Ok(None);
        }
        let data: Vec<Statue> = serde_json::from_value(value["destruction"].clone())?;
        let motions: Vec<MotionObject> = serde_json::from_value(value["motions"].clone())?;
        ensure!(data.len() == 10 && motions.len() == 11, "invalid Rome destruction table");
        for s in &data {
            ensure!((1..=600).contains(&s.duration) && s.sequences.len() <= 128 && s.position.iter().all(|x| x.is_finite()), "invalid statue");
            for q in &s.sequences {
                ensure!(q.start < 600 && q.length <= 512 && q.group < 4096 && q.position.iter().chain(&q.scale).all(|x| x.is_finite()), "invalid statue sequence");
            }
        }
        ensure!(motions.iter().all(|m| m.groups.len() <= 32 && m.motion < 49 && m.position.iter().all(|v| v.is_finite())), "invalid statue motion");
        Ok(Some(Self { broken: vec![false; data.len()], data, motions, active: None, armed: true, round: -1 }))
    }
    pub fn step(&mut self, round: i32, eye: Vec3, target: Vec3, fighting: bool, motion_lengths: &[u32]) {
        if self.round != round {
            if round < self.round {
                self.broken.fill(false);
                self.active = None;
            }
            self.round = round;
            self.armed = true;
        }
        if let Some((index, age)) = &mut self.active {
            *age += 1;
            let statue = &self.data[*index];
            let end = self.motions.iter().filter(|m| m.mask & statue.mask != 0).map(|m| 30 + motion_lengths.get(m.motion).copied().unwrap_or(0)).max().unwrap_or(30);
            if *age >= statue.duration.max(end) {
                self.broken[*index] = true;
                self.active = None;
            }
        }
        if !self.armed || !fighting || self.active.is_some() {
            return;
        }
        let direction = Vec3::new(target.x - eye.x, 0.0, target.z - eye.z).normalize_or_zero();
        // efc_statue_break_trigger: first unbroken statue within the camera's 18-degree cone.
        if let Some(index) = self
            .data
            .iter()
            .enumerate()
            .position(|(i, s)| !self.broken[i] && direction.dot(Vec3::new(s.position[0] - eye.x, 0.0, s.position[1] - eye.z).normalize_or_zero()) > f32::from_bits(0x3f737871))
        {
            self.active = Some((index, 0));
            self.armed = false;
        }
    }
    pub fn static_group(&self, index: usize) -> Option<u32> {
        let s = &self.data[index];
        if let Some((i, age)) = self.active
            && i == index
            && age >= 31
        {
            return None;
        }
        Some(if self.broken[index] { s.broken } else { s.intact })
    }
}
