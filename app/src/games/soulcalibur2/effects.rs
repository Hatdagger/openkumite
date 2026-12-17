//! Combat particles assembled from the local disc's shared effects bank.
//! The original emitter scripts are not decoded. All timing follows the fight.
use anyhow::{ensure, Context, Result};
use glam::{Vec2, Vec3, Vec4};
use kumite_game::soulcalibur2::{
    data::{record, Level},
    Actor, Impact,
};
use kumite_render::{Camera, Particles, Renderer, StaticVertex, Texture};
use ok_soulcalibur2_converter::{archive::sections, model::Model, texture};
use std::{path::Path, sync::Arc};

const SIZE: usize = 512;
pub struct Effects {
    atlas: Arc<Texture>,
    vertices: Vec<StaticVertex>,
    /// Contact locations in normalized screen space for the Practice readout.
    pub marks: [Option<Vec2>; 2],
}

fn vertex(p: Vec3, uv: Vec2, c: Vec4) -> StaticVertex {
    StaticVertex { pos: p.to_array(), uv: uv.to_array(), color: c.to_array(), cell: [0.; 4], normal: [0.; 4] }
}

fn anchor(hit: &Impact, model: &Model) -> Result<Vec3> {
    if let Some(point) = hit.contact {
        return Ok(point);
    }
    let bones = hit.pose.matrices(model, hit.world)?;
    let joint = |i: usize| bones.get(i).map(|m| m.w_axis.truncate()).unwrap_or(hit.world.w_axis.truncate() + Vec3::Y * hit.pose.pose.root.y);
    // Place the contact on the near side of the pre-reaction skeleton.
    let p = match hit.level {
        Level::High => joint(3),
        Level::Low => {
            if (joint(14) - joint(18)).dot(hit.toward_attacker) > 0. {
                joint(14)
            } else {
                joint(18)
            }
        }
        Level::Mid | Level::Unknown => joint(1).lerp(joint(2), 0.44),
    };
    Ok(p + hit.toward_attacker * if hit.guarded { 0.32 } else { 0.17 })
}

impl Effects {
    pub fn load(root: &Path, r: &Renderer) -> Result<Self> {
        let bytes = record(root, 2, 0)?;
        let bank = texture::textures(sections(&bytes).first().context("missing effect bank")?)?;
        let mut atlas = vec![0; SIZE * SIZE * 4];
        // Animated sparks on the left. Flares, soft glow, two streaks and
        // the blue ring on the right. Leave a white texel for the trail.
        for (id, x, y, size) in [(0, 0, 0, 256), (1, 0, 256, 128), (4, 256, 0, 128), (5, 384, 0, 128), (6, 256, 128, 128), (9, 384, 128, 128)] {
            let t = bank.iter().find(|t| t.index == id).context("missing impact texture")?;
            ensure!((t.w as usize, t.h as usize) == (size, size), "unexpected impact sheet dimensions");
            for (dy, row) in t.decode().chunks_exact(size * 4).enumerate() {
                let start = ((y + dy) * SIZE + x) * 4;
                atlas[start..start + row.len()].copy_from_slice(row);
            }
        }
        atlas[(SIZE * SIZE - 1) * 4..].fill(255);
        Ok(Self { atlas: r.texture(SIZE as u32, SIZE as u32, &atlas), vertices: Vec::new(), marks: [None; 2] })
    }
    pub fn begin(&mut self) {
        self.marks = [None; 2];
        self.vertices.clear();
    }

    fn sprite(&mut self, center: Vec3, x: Vec3, y: Vec3, rect: [usize; 4], color: Vec4) {
        let [u, v, w, h] = rect;
        let a = Vec2::new(u as f32 + 0.5, v as f32 + 0.5) / SIZE as f32;
        let b = Vec2::new((u + w) as f32 - 0.5, (v + h) as f32 - 0.5) / SIZE as f32;
        let tl = vertex(center - x + y, a, color);
        let tr = vertex(center + x + y, Vec2::new(b.x, a.y), color);
        let bl = vertex(center - x - y, Vec2::new(a.x, b.y), color);
        let br = vertex(center + x - y, b, color);
        self.vertices.extend([tl, bl, tr, tr, bl, br]);
    }

    pub fn contact(&mut self, id: usize, hit: &Impact, body: &Model, cam: &mut Camera, aspect: f32) -> Result<()> {
        let p = anchor(hit, body)?;
        let clip = cam.projection(aspect) * cam.view() * p.extend(1.);
        if clip.w <= 0. {
            return Ok(());
        }
        self.marks[id] = Some(Vec2::new(0.5, -0.5) * clip.truncate().truncate() / clip.w + Vec2::splat(0.5));
        if hit.age >= 15 {
            return Ok(());
        }
        let eye = (cam.eye - p).normalize_or_zero();
        let right = Vec3::Y.cross(eye).normalize_or_zero();
        let up = eye.cross(right);
        let origin = p + eye * 0.22;
        let age = hit.age as f32;
        let fade = (1. - age / 15.).powi(2);
        let heat = if hit.deflected {
            Vec3::new(0.1, 1., 0.42)
        } else if hit.guarded {
            Vec3::new(0.32, 0.66, 1.)
        } else {
            Vec3::new(1., 0.83, 0.06)
        };
        let size = 0.8 + (hit.damage as f32 / 65.).min(0.6);
        if hit.age < 7 {
            // A landed kick lights both figures down to the boots. Blocks
            // and deflections have a much more local blue or green flash.
            let clash = hit.guarded || hit.deflected;
            cam.hit_radius = cam.hit_radius.max(if clash { 1.28 } else { 2.8 });
            let peak = if clash { 1.15 } else { 1.75 };
            let strength = peak * (1. - age / 7.) * size;
            let light = heat * strength;
            let (color, pos) = cam.hit_light.map_or((light, origin), |(other, q)| ((Vec3::from_array(other) + light) * 0.5, (q + origin) * 0.5));
            cam.hit_light = Some((color.to_array(), pos));
        }
        let (sin, cos) = (0.6 + age * 0.08).sin_cos();
        let radius = (0.28 + age * 0.021) * size;
        let flare = if hit.guarded { [384, 128, 128, 128] } else { [256, 0, 128, 128] };
        self.sprite(origin, (right * cos + up * sin) * radius, (up * cos - right * sin) * radius, flare, heat.lerp(Vec3::ONE, 0.65).extend(fade));
        self.sprite(origin, right * radius, up * radius, [384, 0, 128, 128], heat.extend(0.43 * fade));
        if hit.deflected {
            let ring = 0.17 + age * 0.045;
            self.sprite(origin, right * ring, up * ring, [384, 128, 128, 128], Vec4::new(0.26, 1., 0.74, fade));
        }
        let cell = hit.age as usize;
        if !hit.guarded {
            self.sprite(origin, right * 0.44, up * 0.44, [cell % 4 * 64, cell / 4 * 64, 64, 64], Vec4::ONE);
        }
        // Stretched sparks travel away from contact, with the longer rays
        // carrying momentum in the direction of the incoming strike.
        let forward = -hit.toward_attacker.dot(right);
        for i in 0..10 {
            let phase = i as f32 * 2.4 + hit.damage as f32 * 0.1;
            let (s, c) = phase.sin_cos();
            let v = right * (c + forward * 0.38) + up * s;
            let speed = 0.024 + 0.026 * (phase * 5.).sin().abs();
            let point = origin + v * (0.045 + age * speed) * size - up * (0.00085 * age * age);
            let axis = (v - up * (0.0017 * age / speed)).normalize_or_zero();
            self.sprite(point, axis.cross(eye) * 0.032, axis * speed * 2.1, [256 + (i % 2) * 64, 128, 64, 128], heat.extend(fade));
            if i % 3 == 0 && !hit.guarded {
                self.sprite(point, right * 0.061, up * 0.061, [cell % 4 * 32, 256 + cell / 4 * 32, 32, 32], Vec4::ONE);
            }
        }
        Ok(())
    }
    pub fn dust(&mut self, p: Vec3, tick: usize, cam: &Camera) {
        let axis = Vec3::Y.cross(cam.eye - p).normalize_or_zero();
        let t = tick as f32 / 16.;
        for i in 0..8 {
            let angle = i as f32 * 2.4;
            let (s, c) = angle.sin_cos();
            let pt = p + Vec3::new(c, 0., s) * (0.18 + t * (0.32 + 0.14 * c)) + Vec3::Y * (0.035 + 0.105 * t);
            let w = 0.085 + 0.17 * t;
            self.sprite(pt, axis * w, Vec3::Y * w * 0.55, [384, 0, 128, 128], Vec4::new(0.77, 0.68, 0.53, 0.27 * (1. - t).powi(2)));
        }
    }
    pub fn trail(&mut self, actor: &Actor, finished: usize) {
        let mut prev = None;
        let uv = Vec2::splat(1. - 0.5 / SIZE as f32);
        for (i, &[grip, b]) in actor.swing.iter().rev().enumerate() {
            let a = grip.lerp(b, 0.21);
            let power = (1. - (i + finished) as f32 / 4.).max(0.).powi(2);
            let edge = vertex(b, uv, Vec4::new(1., 0.45, 0.6, 0.55 * power));
            let grip = vertex(a, uv, Vec4::new(1., 0.06, 0.14, 0.03 * power));
            if let Some((old_a, old_b, old_grip, old_edge)) = prev {
                // Do not bridge a hand change or a discontinuous key.
                if a.distance(old_a) > 0.85 || b.distance(old_b) > 1.7 {
                    break;
                }
                self.vertices.extend([old_grip, old_edge, grip, grip, old_edge, edge]);
            }
            prev = Some((a, b, grip, edge));
        }
    }
    pub fn particles(&self) -> Option<Particles<'_>> {
        (!self.vertices.is_empty()).then_some(Particles {
            texture: &self.atlas,
            alpha: &[],
            additive: &[],
            flat_alpha: &[],
            flat_add: &[],
            soft_alpha: &[],
            soft_add: &self.vertices,
            sheets: &[],
            under: &[],
        })
    }
}
