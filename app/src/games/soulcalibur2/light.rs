//! Lighting in the third section of a US stage. Lamp selection and material
//! response are estimates. The colours and orientations come from the pack.
use glam::{Vec2, Vec3, Vec3Swizzles};
use kumite_game::soulcalibur2::stage_direction;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Default)]
struct Lamp {
    direction: Vec3,
    colour: Vec3,
}

pub(super) struct Lighting {
    ambient: Vec3,
    lights: [Lamp; 3],
}

fn hsv(h: f32, s: f32, v: f32) -> Vec3 {
    let channel = |offset: f32| v * (1. - s * (2. - ((h + offset).rem_euclid(6.) - 3.).abs()).clamp(0., 1.));
    Vec3::new(channel(0.), channel(4.), channel(2.))
}

impl Lighting {
    pub fn read(stage: usize, section: &[u8]) -> Self {
        let mut ambient = None;
        let mut lamps = Vec::new();
        // 32 slots after the 0x50-byte header. Some arenas contain several
        // copies of the same setup, plus disabled and alternate lights.
        for record in section.get(80..).unwrap_or_default().as_chunks::<176>().0.iter().take(32) {
            let (words, _) = record.as_chunks::<4>();
            let flags = u32::from_le_bytes(words[8]);
            if flags & 0x8000_0001 != 0x8000_0001 {
                continue;
            }
            let float = |i: usize| f32::from_le_bytes(words[i]);
            let (h, s, v) = (float(4), float(5), float(6));
            if !h.is_finite() || !(0.0..=1.0).contains(&s) || !(0.0..=4.0).contains(&v) {
                continue;
            }
            let colour = hsv(h, s, v);
            match record[36] {
                5 => {
                    ambient.get_or_insert(colour);
                }
                2 | 6 if v > 0. => {
                    let (sp, cp) = (float(0) * TAU).sin_cos();
                    let (sy, cy) = (float(1) * TAU).sin_cos();
                    let direction = stage_direction(stage, Vec3::new(sy * cp, sp, cy * cp));
                    if direction.is_finite() {
                        lamps.push(Lamp { direction, colour });
                    }
                }
                _ => {}
            }
        }
        let priority = |l: &Lamp| l.colour.max_element() * if l.direction.y > 0. { 1. } else { 0.45 };
        lamps.sort_by(|a, b| priority(b).total_cmp(&priority(a)));
        let mut lights = [Lamp::default(); 3];
        let mut count = 0;
        for lamp in lamps {
            if lights[..count].iter().any(|l| l.direction.dot(lamp.direction) > 0.999) {
                continue;
            }
            lights[count] = lamp;
            count += 1;
            if count == lights.len() {
                break;
            }
        }
        if count == 0 {
            lights[0] = Lamp { direction: Vec3::new(0.42, 0.78, 0.46).normalize(), colour: Vec3::ONE };
        }
        // Keep dark stages playable and prevent several bright lamps from
        // clipping an entire costume to white.
        let total = lights.iter().map(|l| l.colour.max_element()).sum::<f32>();
        for lamp in &mut lights {
            let white = Vec3::splat(lamp.colour.max_element());
            lamp.colour = lamp.colour.lerp(white, 0.28) * (1.55 / total.max(1.55));
        }
        let ambient = ambient.unwrap_or(Vec3::splat(0.36)).min(Vec3::ONE);
        Self { ambient, lights }
    }

    pub fn slope(&self) -> Vec2 {
        let key = self.lights[0].direction;
        (key.xz() / key.y.max(0.5)).clamp_length_max(0.94)
    }

    pub fn shade(&self, normal: Vec3, eye: Vec3, metal: bool, occlusion: f32) -> Vec3 {
        let mut rgb = Vec3::splat(0.41) + self.ambient * 0.58 + Vec3::splat(0.095 * normal.y);
        for (i, light) in self.lights.iter().enumerate() {
            let facing = normal.dot(light.direction);
            let diffuse = (facing + 0.1).max(0.) * 0.87;
            let half = (light.direction + eye).normalize_or_zero();
            let spec = normal.dot(half).max(0.).powi(16);
            let shine = if metal { 1.35 * spec * spec } else { 0.20 * spec };
            let visibility = if i == 0 { 1. - 0.62 * occlusion } else { 1. };
            rgb += light.colour * ((diffuse + shine) * visibility);
        }
        rgb.min(Vec3::splat(2.4))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u8, h: f32, s: f32, v: f32, pitch: f32, yaw: f32) -> [u8; 176] {
        let mut r = [0; 176];
        r[32..36].copy_from_slice(&0x8000_0001_u32.to_le_bytes());
        r[36] = kind;
        for (i, value) in [(0, pitch), (4, yaw), (16, h), (20, s), (24, v)] {
            r[i..i + 4].copy_from_slice(&value.to_le_bytes());
        }
        r
    }

    #[test]
    fn rotates_lights_with_the_arena_and_ignores_duplicate_and_disabled_slots() {
        let mut data = vec![0; 80];
        let key = record(2, 0., 1., 1., 0.125, 0.25);
        let mut off = record(6, 4., 1., 2., 0.15, 0.);
        off[32] = 0;
        for r in [key, key, off, record(5, 4., 0.5, 0.4, 0., 0.)] {
            data.extend(r);
        }
        let setup = Lighting::read(20, &data);
        assert_eq!(setup.ambient, Vec3::new(0.2, 0.2, 0.4));
        assert!(setup.slope().abs_diff_eq(Vec2::new(-0.94, 0.), 0.001));
        assert_eq!(setup.lights[1].colour, Vec3::ZERO);
        let lit = setup.shade(Vec3::NEG_X, Vec3::Z, false, 0.);
        let dark = setup.shade(Vec3::X, Vec3::Z, false, 0.);
        assert!(lit.x > lit.z && lit.x > dark.x);
        assert!(dark.z > dark.x);
    }

    #[test]
    fn missing_or_invalid_light_data_has_a_finite_fallback() {
        let fallback = Lighting::read(0, &[]);
        let mut data = vec![0; 80];
        data.extend(record(2, 1., 1., 1., f32::NAN, 0.));
        data.extend(record(5, 1., 0., f32::INFINITY, 0., 0.));
        data.extend([0; 175]);
        let setup = Lighting::read(0, &data);
        assert_eq!(setup.slope(), fallback.slope());
        assert_eq!(setup.ambient, fallback.ambient);
        assert!(setup.shade(Vec3::Y, -setup.lights[0].direction, true, 0.).is_finite());
    }
}
