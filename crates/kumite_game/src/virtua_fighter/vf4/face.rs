//! Facial expression timing from Evolution's rob_face_set / disp_face_and_eyes.
//! This visual random stream is independent of combat and saved with rollback state.
#[derive(Clone, Debug)]
pub struct Face {
    flags: u8,
    count: i16,
    seed: u32,
    pub eye: u8,
}
impl Face {
    pub fn new(side: usize) -> Self {
        Self { flags: 0, count: 0, seed: 0x4680_1923 ^ side as u32, eye: 0 }
    }
    pub fn event(&mut self, expression: i32) {
        match expression {
            1 => self.flags |= 2,
            2 => self.flags |= 8,
            _ => self.flags = 0,
        }
    }
    pub fn expression(&self) -> usize {
        if self.flags & 8 != 0 {
            2
        } else if self.flags & 6 != 0 {
            1
        } else if self.flags & 16 != 0 {
            3
        } else {
            0
        }
    }
    fn random(&mut self) -> u32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed
    }
    pub fn step(&mut self, blink: bool) {
        if self.flags & 8 != 0 {
            self.flags = 8;
        } else if self.flags & 2 != 0 {
            self.flags = (self.flags & !2) | 4;
            self.count = 10;
        } else if self.flags & 0x14 != 0 {
            let flag = if self.flags & 4 != 0 {
                4
            } else {
                self.flags = 16;
                16
            };
            self.count -= 1;
            if self.count < 0 {
                self.count = 0;
                self.flags &= !flag;
            }
        } else if blink && self.random().is_multiple_of(100) {
            self.flags = 16;
            self.count = (self.random() % 9) as i16;
        }
    }
}

use anyhow::{Context, Result};
use glam::{Mat4, Vec3};
use ok_vf4_converter::rig::{eval_keys, NodeChannels};
use serde_json::Value;
use std::path::Path;

/// The talking face uses translation deformation, not the body's FK/IK rig.
pub struct Rig {
    pub names: Vec<String>,
    offsets: [Vec3; 33],
    flags: [u32; 33],
    corrections: [Mat4; 31],
    basis: Mat4,
    y_adjust: f32,
}
impl Rig {
    pub fn load(root: &Path, character: usize, costume: usize) -> Result<Self> {
        let v: Value = serde_json::from_slice(&kumite_fs::read(&root.join("gameplay/facial_animation.json"))?)?;
        let c = &v["characters"][character];
        anyhow::ensure!(c["nodes"].as_array().is_some_and(|a| a.len() == 33), "invalid facial node table");
        let mat = |v: &Value| -> Result<Mat4> {
            let values = v.as_array().context("missing facial matrix")?;
            anyhow::ensure!(values.len() == 16, "invalid facial matrix");
            let values: Vec<f32> = values.iter().map(|x| x.as_f64().filter(|x| x.is_finite()).map(|x| x as f32).context("invalid facial matrix value")).collect::<Result<_>>()?;
            Ok(Mat4::from_cols_slice(&values))
        };
        let corrections = (0..31).map(|i| mat(&c["corrections"][costume.min(1)][i])).collect::<Result<Vec<_>>>()?;
        Ok(Self {
            names: v["names"].as_array().context("missing facial names")?.iter().map(|s| s.as_str().unwrap_or_default().to_string()).collect(),
            offsets: std::array::from_fn(|i| Vec3::from_array(std::array::from_fn(|k| c["nodes"][i]["translation"][k].as_f64().unwrap_or(0.0) as f32))),
            flags: std::array::from_fn(|i| c["nodes"][i]["flags"].as_u64().unwrap_or(0) as u32),
            corrections: std::array::from_fn(|i| corrections[i]),
            basis: mat(&v["basis"])?,
            // apply_face_mesh_mat 0x2b34dc: costume authoring origins.
            y_adjust: match character {
                1 => f32::from_bits(0x3f94_0831),
                5 => f32::from_bits(0x3a56_f545),
                9 => f32::from_bits(0x3ac3_4c1b),
                11 => f32::from_bits(0x3f94_7ae1),
                12 => f32::from_bits(0x3f93_7c1c),
                _ => 0.0,
            },
        })
    }
    /// mot_calc_kao_loop's fixed hierarchy; curves have already been converted
    /// to the engine's channel order. Like the body, sample counter minus one.
    pub fn nodes(&self, ch: &NodeChannels, frame: f32) -> [Mat4; 31] {
        let sample = |n: usize, k: usize| ch.nodes.get(n).and_then(|c| c[k].as_deref()).map_or(0.0, |keys| eval_keys(keys, (frame - 1.0).max(0.0)));
        let mut out = [Mat4::IDENTITY; 31];
        out[0] = Mat4::from_scale(Vec3::splat(10.0)) * Mat4::from_translation(self.offsets[0]);
        out[1] = out[0] * Mat4::from_scale(Vec3::splat(f32::from_bits(0x3c85_33b1)));
        for n in 2..31 {
            let parent = match n {
                3..=9 => 2,
                11..=12 => 10,
                14..=28 => 13,
                _ => 1,
            };
            let dynamic = matches!(n, 3..=9 | 14..=29);
            let t = if dynamic {
                Vec3::new(sample(n, 0), sample(n, 1), sample(n, 2)) * 0.1
            } else if matches!(n, 2 | 13) || self.flags[n] & 0x100 != 0 {
                self.offsets[n]
            } else {
                Vec3::ZERO
            };
            let rotation = if dynamic && self.flags[n] & 0x800 != 0 {
                // PS2 stores these angles in signed 16-bit turns before RzRyRx.
                let a = |k| ((sample(n, k) * (65536.0 / std::f32::consts::TAU)).round() as i32 as i16) as f32 * (std::f32::consts::TAU / 65536.0);
                Mat4::from_rotation_z(a(5)) * Mat4::from_rotation_y(a(4)) * Mat4::from_rotation_x(a(3))
            } else {
                Mat4::IDENTITY
            };
            out[n] = out[parent] * Mat4::from_translation(t) * rotation;
        }
        out
    }
    /// Deltas in body bind coordinates. The draw path applies head skinning
    /// once; applying the face asset's old inverse binds again distorts it.
    pub fn deltas(&self, ch: &NodeChannels, frame: f32) -> [Vec3; 31] {
        let nodes = self.nodes(ch, frame);
        std::array::from_fn(|n| (self.basis * nodes[n] * self.corrections[n]).w_axis.truncate() - Vec3::Y * self.y_adjust)
    }
    /// set_eye_matrix uses the left eye's authored angles for both eyeballs;
    /// c_eye_* supplies each rotation pivot. Mirroring exchanges channels.
    pub fn eye_rotation(ch: &NodeChannels, frame: f32, mirror: bool, character: usize, costume: usize) -> Mat4 {
        let n = if mirror { 32 } else { 31 };
        let a = |k: usize| ch.nodes.get(n).and_then(|c| c[k].as_deref()).map_or(0.0, |keys| eval_keys(keys, (frame - 1.0).max(0.0)));
        let quant = |v: f32| (v * (65536.0 / std::f32::consts::TAU)).round() as i32 as i16 as f32 * (std::f32::consts::TAU / 65536.0);
        let sign = if mirror { -1.0 } else { 1.0 };
        let [rx, ry, rz] = [quant(a(3)) * sign, quant(a(4)), quant(a(5)) * sign];
        let (z, y) = match character {
            14 => (rz, -ry + 1729.0 * (std::f32::consts::TAU / 65536.0)),
            10 => (ry, rz * if costume == 0 { 1.0 } else { -1.0 }),
            _ => (rz, -ry),
        };
        Mat4::from_rotation_z(z) * Mat4::from_rotation_y(y) * Mat4::from_rotation_x(rx)
    }

    pub fn slot(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name || (n == "face_skl" && name.ends_with("face_skl")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transient_expression_expires_and_persistent_takes_priority() {
        let mut f = Face::new(0);
        f.event(1);
        f.step(false);
        for _ in 0..10 {
            assert_eq!(f.expression(), 1);
            f.step(false);
        }
        assert_eq!(f.expression(), 1);
        f.step(false);
        assert_eq!(f.expression(), 0);
        f.event(1);
        f.event(2);
        for _ in 0..100 {
            f.step(false);
            assert_eq!(f.expression(), 2);
        }
        f.event(0);
        assert_eq!(f.expression(), 0);
    }
    #[test]
    fn blinks_are_brief_and_rollback_reproducible() {
        let mut f = Face::new(0);
        for _ in 0..2000 {
            f.step(true);
            if f.expression() == 3 {
                break;
            }
        }
        assert_eq!(f.expression(), 3);
        let mut saved = f.clone();
        for _ in 0..10 {
            f.step(false);
            saved.step(false);
            assert_eq!(f.expression(), saved.expression());
        }
        assert_eq!(f.expression(), 0);
    }
}
