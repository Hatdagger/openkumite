//! Evolution's New York search light, evaluated per fighter in world space.
//! `rob_search_lightx2` creates two lobes, but `nyc_light_ctrl` installs only
//! the first in that fighter's ROB_LIGHT slot 1 (0x27f6d8..0x27f6f4).

use anyhow::{ensure, Context, Result};
use glam::{Mat4, Vec3};
use serde::Deserialize;

#[derive(Clone, Deserialize)]
pub struct SearchLights {
    pub positions: [[f32; 3]; 2],
    pub color: [f32; 3],
    pub spread_degrees: f32,
    pub gain: f32,
    pub back_color_limit: f32,
}

/// mot_calc_ctrl's F+0x180 basis: motion centre matrix followed by
/// nlRotateRY(matrix[0].y). Its transformed +Z gives F+0x166.
pub fn body_tilt(centre: Mat4) -> i16 {
    let basis = centre * Mat4::from_rotation_y(centre.x_axis.y);
    (libm::asinf((-basis.z_axis.y).clamp(-1.0, 1.0)) * (65536.0 / core::f32::consts::TAU)) as i32 as i16
}

#[derive(Clone, Deserialize)]
pub struct Curve {
    pub default: f32,
    pub keys: Vec<[f32; 4]>,
}

impl Curve {
    pub fn sample(&self, seconds: f32) -> f32 {
        let frame = seconds * 60.0;
        let Some(first) = self.keys.first() else { return self.default };
        if frame <= first[0] {
            return first[3];
        }
        for pair in self.keys.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            if frame <= b[0] {
                let span = (b[0] - a[0]) / 60.0;
                let u = (frame - a[0]) / (b[0] - a[0]);
                let u2 = u * u;
                let u3 = u2 * u;
                return (2.0 * u3 - 3.0 * u2 + 1.0) * a[3] + (u3 - 2.0 * u2 + u) * span * a[2] + (-2.0 * u3 + 3.0 * u2) * b[3] + (u3 - u2) * span * b[1];
            }
        }
        self.keys.last().map_or(self.default, |v| v[3])
    }
}

#[derive(Clone, Deserialize)]
pub struct LightCurve {
    pub kind: String,
    pub channels: Vec<Curve>,
}

#[derive(Clone, Deserialize)]
pub struct Program {
    pub start: f32,
    pub end: f32,
    pub looping: bool,
    pub lights: Vec<LightCurve>,
}

impl Program {
    pub fn time(&self, ticks: u64) -> f32 {
        let elapsed = ticks as f64 / 60.0;
        let span = f64::from(self.end - self.start);
        self.start + if self.looping { elapsed % span } else { elapsed.min(span) } as f32
    }

    pub fn sample(&self, ticks: u64) -> Vec<LocalLight> {
        self.sample_seconds(self.time(ticks))
    }

    pub fn sample_seconds(&self, seconds: f32) -> Vec<LocalLight> {
        self.lights
            .iter()
            .map(|l| {
                let v: Vec<_> = l.channels.iter().map(|c| c.sample(seconds)).collect();
                let xyz = |i| Vec3::new(v[i], v[i + 1], v[i + 2]);
                match l.kind.as_str() {
                    "spot" => LocalLight { position: xyz(0), direction: (xyz(3) - xyz(0)).normalize_or_zero(), color: xyz(6), spot: true },
                    _ => LocalLight { position: xyz(0), direction: Vec3::ZERO, color: xyz(3) * 0.5, spot: false },
                }
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LocalLight {
    pub position: Vec3,
    pub direction: Vec3,
    pub color: Vec3,
    pub spot: bool,
}

impl LocalLight {
    /// el_set_light_info's point/spot coefficients and
    /// El3D_apply_material_light's squared cone response. SI start/end
    /// distances and cone angles are retained in the export, but this PS2
    /// path replaces them with these coefficients.
    pub fn diffuse(&self, position: Vec3, normal: Vec3) -> Vec3 {
        let delta = self.position - position;
        let distance2 = delta.length_squared().max(0.000001);
        let toward = delta / distance2.sqrt();
        let cone = if self.spot { ((-toward.dot(self.direction) - 0.998) * 438.0).max(0.0).powi(2).min(1.0) } else { 1.0 };
        let attenuation = if self.spot { 1.0 / (0.001 * distance2) } else { 1.0 / (1.0 + 0.1 * distance2) };
        self.color * (normal.dot(toward).max(0.0) * cone * attenuation)
    }
}

#[derive(Clone, Deserialize)]
pub struct BeamData {
    pub beam_offset: f32,
    pub beam_length: f32,
    pub beam_file: String,
    pub beacon_position: [f32; 3],
    pub beacon_switch: f32,
    pub fighter_beam_groups: [u32; 2],
    pub scenery_beam_groups: [u32; 2],
    pub scenery_beam_positions: [[f32; 3]; 2],
}

pub struct Environment {
    pub programs: Vec<Program>,
    pub beams: BeamData,
}

impl Environment {
    pub fn load(root: &std::path::Path) -> Result<Option<Self>> {
        let path = root.join("gameplay/dynamic_lights.json");
        if !kumite_fs::exists(&path) {
            return Ok(None);
        }
        let v: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&path)?)?;
        if v["programs"].is_null() {
            return Ok(None);
        }
        ensure!(v["format"] == "vf4evo_dynamic_lights", "unknown dynamic lighting format");
        let programs: Vec<Program> = serde_json::from_value(v["programs"].clone())?;
        ensure!(programs.len() == 7, "invalid lighting program count");
        for (p, count) in programs.iter().zip([2, 3, 1, 2, 4, 4, 3]) {
            ensure!(p.lights.len() == count, "invalid stage light count");
            ensure!(p.start.is_finite() && p.end.is_finite() && p.end > p.start && p.end < 120.0 && p.lights.len() <= 16, "invalid lighting program");
            for l in &p.lights {
                let width = match l.kind.as_str() {
                    "point" => 8,
                    "spot" => 13,
                    _ => anyhow::bail!("unsupported scenery light"),
                };
                ensure!(l.channels.len() == width, "invalid light channels");
                for c in &l.channels {
                    ensure!(c.default.is_finite() && c.keys.len() <= 2048 && c.keys.iter().flatten().all(|v| v.is_finite()) && c.keys.windows(2).all(|v| v[0][0] < v[1][0]), "invalid light curve");
                }
            }
        }
        let beams: BeamData = serde_json::from_value(v["NYC"].clone())?;
        ensure!(beams.beam_file == "stages/effects/evoef_nyc.glb" && beams.beacon_position.iter().all(|v| v.is_finite()) && beams.beacon_switch.is_finite(), "invalid beam source");
        ensure!(beams.beam_length.is_finite() && beams.beam_length > 0.0 && beams.beam_offset.is_finite() && beams.scenery_beam_positions.iter().flatten().all(|v| v.is_finite()), "invalid beam data");
        Ok(Some(Self { programs, beams }))
    }
}

pub struct FighterLight {
    /// Multiplier on the original ROB_LIGHT ambient.
    pub ambient_scale: f32,
    /// Display-byte lighting units, like the converted infinite lights.
    pub color: Vec3,
    pub toward: Vec3,
}

pub fn angle(x: f32, z: f32) -> i16 {
    (libm::atan2f(x, z) * (65536.0 / core::f32::consts::TAU)) as i32 as i16
}

impl SearchLights {
    pub fn load(root: &std::path::Path, stage: &str) -> Result<Option<Self>> {
        if stage != "NYC" {
            return Ok(None);
        }
        let path = root.join("gameplay/dynamic_lights.json");
        if !kumite_fs::exists(&path) {
            return Ok(None);
        }
        let v: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&path)?)?;
        ensure!(v["format"] == "vf4evo_dynamic_lights", "unknown dynamic lighting format");
        let lights: Self = serde_json::from_value(v[stage].clone()).context("invalid NYC lights")?;
        ensure!(
            lights.positions.iter().flatten().all(|v| v.is_finite() && v.abs() < 1000.0)
                && lights.color.iter().all(|v| v.is_finite() && (0.0..=16.0).contains(v))
                && lights.spread_degrees.is_finite()
                && (0.0..=180.0).contains(&lights.spread_degrees)
                && lights.gain.is_finite()
                && (0.0..=16.0).contains(&lights.gain)
                && lights.back_color_limit.is_finite()
                && (0.0..=16.0).contains(&lights.back_color_limit),
            "invalid NYC light parameters"
        );
        Ok(Some(lights))
    }

    /// `centre` is motion node 46 (F+0x8c). `camera_yaw` looks from the
    /// camera target toward the eye. `tilt` is the original F+0x166 angle.
    pub fn fighter(&self, side: usize, centre: Vec3, camera_yaw: i16, tilt: i16) -> FighterLight {
        let to_light = Vec3::from(self.positions[side.min(1)]) - centre;
        let yaw = angle(to_light.x, to_light.z);
        // Preserve the original short-angle wrapping, including the -32768 seam.
        let separation = yaw.wrapping_sub(camera_yaw).wrapping_abs() as f32 / 32768.0;
        let spread = (0.5 + self.spread_degrees * separation * (65536.0 / 360.0)) as i32 as i16;
        let pitch = angle(to_light.y, (to_light.x * to_light.x + to_light.z * to_light.z).sqrt());
        let tilt = i32::from(tilt).abs().min(16384) as f32 / 16384.0;
        let pitch = (pitch as f32 * (1.0 - tilt * separation)) as i32 as i16;
        let yaw = yaw.wrapping_add(spread) as f32 * (core::f32::consts::TAU / 65536.0);
        let pitch = pitch as f32 * (core::f32::consts::TAU / 65536.0);
        let toward = Vec3::new(libm::sinf(yaw) * libm::cosf(pitch), libm::sinf(pitch), libm::cosf(yaw) * libm::cosf(pitch));
        let color = Vec3::from(self.color) * 0.5;
        let squared = separation * separation;
        FighterLight { ambient_scale: 1.0 - 0.5 * squared, color: (color + Vec3::splat((self.back_color_limit - color.max_element()) * squared)) * self.gain, toward }
    }
}

/// El3D material highlights: front-facing reflected eye, squared lobe.
pub fn specular(position: Vec3, normal: Vec3, eye: Vec3, toward: Vec3) -> f32 {
    let incident = (position - eye).normalize_or_zero();
    let facing = incident.dot(normal);
    if facing >= 0.0 {
        return 0.0;
    }
    (incident - 2.0 * facing * normal).dot(toward).max(0.0).powi(2)
}
