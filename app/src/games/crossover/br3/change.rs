//! BR3 move 0xbe. Its three common effect models are in the disc export.
//! Place the camera-facing meshes in the new view and the third on the
//! actual arena floor. All timings are relative to motion 26, including
//! the residual electricity after control returns to the fighter.
use super::{Br3Model, Context, Fighter, Path, Renderer, Result};
use glam::{Mat4, Vec3};
use kumite_game::tekken::vfx::{Blend, Sprite};
use kumite_render::{Camera, StaticVertex, Texture};
use std::sync::Arc;

type Sheet = (Arc<Texture>, Vec<StaticVertex>, Vec<StaticVertex>, Vec<StaticVertex>);

struct Mesh(Vec<(Arc<Texture>, Vec<StaticVertex>)>);

impl Mesh {
    fn load(r: &Renderer, root: &Path, id: u32) -> Result<Self> {
        let file = root.join(format!("models/CHR/CMN/{id}.glb"));
        let m = Br3Model::from_glb(&std::fs::read(&file)?).map_err(anyhow::Error::msg)?;
        let mut layers = vec![];
        for draw in &m.draws {
            let im = draw.image.and_then(|i| m.images.get(i)).context("missing BR3 effect image")?;
            let texture = r.texture_smooth_clamped(im.width, im.height, &im.rgba);
            let mut vertices = vec![];
            for &index in &m.indices[draw.first as usize..(draw.first + draw.count) as usize] {
                let v = &m.vertices[index as usize];
                // The white ring takes its violet tint from the effect
                // lighting, which is separate from the cage lighting.
                let color = if id == 1025 { [0.60, 0.29, 1., 1.] } else { v.color };
                vertices.push(StaticVertex { pos: v.pos, uv: v.uv, color, cell: [0.; 4], normal: [0.; 4] });
            }
            layers.push((texture, vertices));
        }
        Ok(Self(layers))
    }

    fn draw(&self, world: Mat4, opacity: f32, additive: bool, sheets: &mut Vec<Sheet>) {
        for (texture, vertices) in &self.0 {
            let mut v = vertices.clone();
            for p in &mut v {
                p.pos = world.transform_point3(Vec3::from(p.pos)).to_array();
                p.color[3] *= opacity;
            }
            if additive {
                sheets.push((texture.clone(), vec![], v, vec![]));
            } else {
                sheets.push((texture.clone(), v, vec![], vec![]));
            }
        }
    }
}

pub(in crate::games::crossover) struct Change {
    ring: Mesh,
    flare: Mesh,
    ground: Mesh,
    arcs: Arc<Texture>,
}

impl Change {
    pub(super) fn load(r: &Renderer, root: &Path) -> Result<Self> {
        let pixels = std::fs::read(root.join("game/image00/CHR/CMN/1050.TI"))?;
        let im = kumite_game::bloody_roar::formats::br3_ti::decode(&pixels, 0).context("invalid BR3 arc sheet")?;
        Ok(Self { ring: Mesh::load(r, root, 1025)?, flare: Mesh::load(r, root, 1017)?, ground: Mesh::load(r, root, 1018)?, arcs: r.texture_smooth_clamped(im.width, im.height, &im.rgba) })
    }

    pub(in crate::games::crossover) fn draw(&self, fighter: &Fighter, at: Vec3, cam: &mut Camera, sheets: &mut Vec<Sheet>) {
        let Some(frame) = fighter.change_frame() else { return };
        let joints = fighter.effect_joints();
        let center = joints[1].midpoint(joints[5]);
        let normal = (cam.eye - center).normalize_or_zero();
        let right = Vec3::Y.cross(normal).normalize_or_zero();
        let up = normal.cross(right);
        // Both billboard models are authored on the local XZ plane.
        let plane = Mat4::from_cols(right.extend(0.), normal.extend(0.), up.extend(0.), (center + normal * 0.38).extend(1.));
        let t = frame as f32;
        if !fighter.beast() {
            // The crossover drains the meter on a timer. Leave control
            // with the player and release the ring as the form ends.
            self.ring.draw(plane * Mat4::from_scale(Vec3::splat(1.0 + t * 0.21)), 0.8 * (1.0 - t / 16.), true, sheets);
            return;
        }
        if frame <= 13 {
            let scale = if frame <= 6 { 5.2 - t * 0.8 / 6. } else { 4.4 - (t - 6.) * 0.45 };
            let gain = (10. + 29.5 * t).min(128.).min(128. - (t - 6.) * 14.75);
            self.ring.draw(plane * Mat4::from_scale(Vec3::splat(scale)), gain / 128., true, sheets);
        }
        if (13..=30).contains(&frame) {
            let gain = (1.0 - (t - 21.).abs() / 10.).max(0.);
            cam.hit_light = Some(([0.56 * gain, 0.35 * gain, 0.96 * gain], center + normal * 0.65));
            let a = (t - 13.).min(6.);
            let b = (t - 19.).clamp(0., 4.);
            let c = (t - 23.).max(0.);
            let radius = 0.6 + 0.5 * a + 0.3 * b + 0.175 * c;
            let height = 1. + 2.6 * a / 6. - 0.6 * b - 0.1 * c;
            let world = Mat4::from_translation(at + Vec3::Y * 0.009) * Mat4::from_rotation_y(0.74) * Mat4::from_scale(Vec3::new(radius, height, radius));
            self.ground.draw(world, (48. - 6. * c) / 128., true, sheets);
        }
        if (13..=26).contains(&frame) {
            let a = (t - 13.).min(5.);
            let b = (t - 18.).clamp(0., 5.);
            let c = (t - 23.).max(0.);
            let scale = 1. + 0.48 * a - 0.25 * c;
            let angle = (9. * a + 6. * b + 10. * c).to_radians();
            self.flare.draw(plane * Mat4::from_rotation_y(angle) * Mat4::from_scale(Vec3::splat(scale)), 1. - c * 0.25, false, sheets);
        }
        if frame >= 25 {
            // Pairs of eight-cell strips travel from the ankles up the rig.
            let mut arcs = vec![];
            for (i, slot) in [17, 20, 16, 19, 15, 18, 1, 4, 9, 13, 10, 14].into_iter().enumerate() {
                let start = 25 + (i as u32 / 2) * 5;
                let Some(age) = frame.checked_sub(start).filter(|&n| n < 26) else { continue };
                let weight = (1. - age as f32 / 26.).sqrt();
                arcs.push(Sprite {
                    pos: joints[slot],
                    size: 0.54,
                    cell: (age / 2 + i as u32) % 8,
                    color: [weight, weight, weight, 0.52 * weight],
                    blend: Blend::Alpha,
                    mirror: i % 2 == 0,
                    nearer: 0.28,
                    sheet: 0,
                    flat: None,
                });
            }
            let mut vertices = vec![];
            super::super::effect_quads(&arcs, (4, 2), cam, &mut vec![], &mut vec![], &mut vertices);
            sheets.push((self.arcs.clone(), vertices, vec![], vec![]));
        }
    }
}
