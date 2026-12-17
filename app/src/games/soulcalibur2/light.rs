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
    pub(super) haze: Option<(Vec3, f32, f32)>,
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
            // The castle uses 1 for the live set and 6 for the alternate
            // bank. Its records lack the high bit present on other stages.
            if !(flags & 0x8000_0001 == 0x8000_0001 || (stage == 76 && flags == 1)) {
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
            lamp.colour = lamp.colour.lerp(white, 0.10) * (1.55 / total.max(1.55));
        }
        let ambient = ambient.unwrap_or(Vec3::splat(0.36)).min(Vec3::ONE);
        // US stage lighting header. Enabled sets include a hue in
        // sixths of a circle, saturation, intensity and near/far planes.
        let haze = section.get(0..28).and_then(|h| {
            if h[2] != 1 {
                return None;
            }
            let (fields, _) = h.as_chunks::<4>();
            let field = |i: usize| f32::from_le_bytes(fields[i]);
            let (h, s, v, near, far) = (field(1), field(2), field(3), field(5), field(6));
            if !h.is_finite() || !(0.0..=1.0).contains(&s) || !(0.0..=1.0).contains(&v) || !(0.0..=10000.0).contains(&near) || !far.is_finite() || far <= near + 0.01 {
                return None;
            }
            Some((hsv(h, s, v), near, far))
        });
        Self { ambient, lights, haze }
    }

    pub fn slope(&self) -> Vec2 {
        let key = self.lights[0].direction;
        (key.xz() / key.y.max(0.5)).clamp_length_max(0.94)
    }

    pub fn stage_light(&self) -> kumite_render::StageLight {
        let [key, fill, back] = self.lights;
        kumite_render::StageLight {
            ambient: Vec3::splat(0.31) + self.ambient * 0.72,
            key: key.colour * 1.05,
            toward: key.direction,
            material: Vec3::ONE,
            fill: Vec3::ZERO,
            pulse: None,
            more: Some([(fill.colour, fill.direction), (back.colour, back.direction)]),
        }
    }
}

/// Painted vertex colours describe pools of light and shade on the floor.
/// Sample the closest visible layer under a fighter, even where a decorative
/// surface sits a few centimetres above the flat collision floor.
pub(super) struct Patch {
    origin: Vec2,
    u: Vec2,
    v: Vec2,
    heights: Vec3,
    values: Vec3,
}

impl Patch {
    pub fn new([a, b, c]: [Vec3; 3], colours: [Vec3; 3]) -> Option<Self> {
        let heights = Vec3::new(a.y, b.y, c.y);
        let n = (b - a).cross(c - a);
        if heights.min_element() > 0.6 || heights.max_element() < -0.45 || n.y.abs() < 1e-6 || n.y * n.y < 0.5 * n.length_squared() {
            return None;
        }
        let values = Vec3::from_array(colours.map(|rgb| rgb.dot(Vec3::new(0.21, 0.72, 0.07))));
        Some(Self { origin: a.xz(), u: (c - a).xz().perp() / n.y, v: (a - b).xz().perp() / n.y, heights, values })
    }

    fn sample(&self, point: Vec3) -> Option<(f32, f32)> {
        let p = point.xz() - self.origin;
        let (u, v) = (self.u.dot(p), self.v.dot(p));
        if u < 0. || v < 0. || u + v > 1. {
            return None;
        }
        let weights = Vec3::new(1. - u - v, u, v);
        let y = weights.dot(self.heights);
        ((y - point.y).abs() < 0.1).then(|| (y, weights.dot(self.values)))
    }
}

pub(super) fn surface(patches: &[Patch], p: Vec3) -> Option<(f32, f32)> {
    patches.iter().filter_map(|face| face.sample(p)).max_by(|a, b| a.0.total_cmp(&b.0))
}

pub(super) fn exposure(patches: &[Patch], centre: Vec3) -> f32 {
    let mut total = 0.;
    let mut count = 0.;
    // Average across a short footprint so narrow seams don't flash on a step.
    for direction in [Vec3::ZERO, Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        let p = centre + 0.19 * direction;
        if let Some((_, brightness)) = surface(patches, p) {
            total += brightness;
            count += 1.;
        }
    }
    if count == 0. {
        1.
    } else {
        (1. + (total / count - 0.79) * 0.78).clamp(0.72, 1.23)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_follows_painted_tiles_and_skips_the_ceiling() {
        let triangle = [Vec3::ZERO, Vec3::X * 3., Vec3::Z * 3.];
        let flat = |y, intensity| Patch::new(triangle.map(|v| v + Vec3::Y * y), [Vec3::splat(intensity); 3]).unwrap();
        let points = [flat(0., 1.), flat(0.025, 0.45), flat(0.5, 1.)];
        assert!(exposure(&points, Vec3::new(0.6, 0., 0.6)) < 0.8);
        assert_eq!(exposure(&points, Vec3::NEG_X), 1.);
        let tile = Patch::new(triangle, [Vec3::ZERO, Vec3::ONE, Vec3::splat(0.5)]).unwrap();
        assert_eq!(tile.sample(Vec3::X * 1.5), Some((0., 0.5)));
        assert!(Patch::new([Vec3::ZERO, Vec3::X, Vec3::Y], [Vec3::ONE; 3]).is_none());
    }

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
        let light = setup.stage_light();
        assert!(light.key.x > light.key.z);
        assert!(light.ambient.z > light.ambient.x);
        assert!(light.toward.x < 0.);
    }

    #[test]
    fn castle_prefers_live_bank_and_haze_requires_valid_planes() {
        let mut data = vec![0; 80];
        let mut active = record(6, 4., 0.75, 0.7, 0.1, 0.);
        active[35] = 0;
        let mut alternate = record(2, 0., 0.8, 1.0, 0.1, 0.);
        alternate[32..36].copy_from_slice(&6u32.to_le_bytes());
        data.extend(active);
        data.extend(alternate);
        let castle = Lighting::read(76, &data);
        assert!(castle.lights[0].colour.z > castle.lights[0].colour.x);
        assert_eq!(Lighting::read(20, &data).lights[0].colour, Vec3::ONE);
        data[2] = 1;
        assert!(Lighting::read(90, &data).haze.is_none());
        for (i, v) in [(4, 0.6f32), (8, 0.1), (12, 0.3), (20, 20.), (24, 700.)] {
            data[i..i + 4].copy_from_slice(&v.to_le_bytes());
        }
        let (colour, near, far) = Lighting::read(90, &data).haze.unwrap();
        assert_eq!((near, far), (20., 700.));
        assert!(colour.x > colour.y && colour.y > colour.z);
        data[24..28].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Lighting::read(90, &data).haze.is_none());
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
        assert!(setup.stage_light().toward.is_normalized());
    }
}
