//! Four selectable fighters lack menu art in the standard portrait bank.
//! Render their head and shoulders once at menu size. This works before a
//! match has a scene, and does not require a GPU readback on mobile or web.
use anyhow::{ensure, Context, Result};
use glam::{Vec2, Vec3};
use ok_soulcalibur2_converter::{
    archive::sections,
    model::{self, Surface},
    texture,
};

pub const W: usize = 192;
pub const H: usize = 144;

pub fn portrait(bytes: &[u8]) -> Result<Vec<u8>> {
    let parts = sections(bytes);
    let body = parts.first().context("missing portrait model")?;
    let textures = texture::textures(body)?;
    let model = model::read(body, &textures)?;
    let points = model.pose(&model::world(&model.joints)?)?;
    let top = points.iter().map(|(p, _)| p.y).fold(f32::NEG_INFINITY, f32::max);
    let scale = H as f32 / 0.39;
    let project = |p: Vec3| Vec3::new((-p.z * 0.94 + p.x * 0.34) * scale + W as f32 * 0.56, (top - p.y) * scale + 2., -p.x * 0.94 - p.z * 0.34);
    let light = Vec3::new(-0.58, 0.74, -0.36);
    let verts = points.iter().map(|(v, n)| (project(*v), (1.14 + 0.76 * n.dot(light)).clamp(0.76, 2.24))).collect::<Vec<_>>();
    let mut pixels = vec![0; W * H * 4];
    let mut depth = vec![f32::NEG_INFINITY; W * H];
    let mut budget = 10_000_000usize;
    let mut cache = std::collections::BTreeMap::new();
    for d in &model.draws {
        let Some(t) = d.texture.and_then(|id| textures.iter().find(|t| t.index == id)) else { continue };
        let rgba = cache.entry(t.index).or_insert_with(|| t.decode());
        let surface = model::diffuse(false, d.material, Some(rgba));
        if surface == Surface::Omit {
            continue;
        }
        for triangle in model.indices[d.indices.clone()].as_chunks::<3>().0 {
            let ids = triangle.map(|i| i as usize);
            let [a, b, c] = ids.map(|i| verts[i].0);
            let min = a.min(b).min(c).truncate().floor().max(Vec2::ZERO);
            let max = a.max(b).max(c).truncate().ceil().min(Vec2::new(W as f32, H as f32));
            if !min.cmplt(max).all() {
                continue;
            }
            let area = (b - a).truncate().perp_dot((c - a).truncate());
            if area.abs() < 0.0001 {
                continue;
            }
            budget = budget.checked_sub(((max.x - min.x) * (max.y - min.y)) as usize).context("excessive portrait detail")?;
            let [uv_a, uv_b, uv_c] = ids.map(|i| model.vertices[i].uv);
            let lights = Vec3::from_array(ids.map(|i| verts[i].1 * model.vertices[i].color.x));
            for y in min.y as usize..max.y as usize {
                for x in min.x as usize..max.x as usize {
                    let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a.truncate();
                    let s = q.perp_dot((c - a).truncate()) / area;
                    let r = (b - a).truncate().perp_dot(q) / area;
                    let weights = Vec3::new(1. - s - r, s, r);
                    let z = weights.dot(Vec3::new(a.z, b.z, c.z));
                    let i = y * W + x;
                    if weights.min_element() < 0. || z <= depth[i] {
                        continue;
                    }
                    let uv = uv_a * weights.x + uv_b * s + uv_c * r;
                    let at = |x: f32, n: u32| ((x.rem_euclid(1.) * n as f32) as u32).min(n - 1) as usize;
                    let j = (at(uv.y, t.h) * t.w as usize + at(uv.x, t.w)) * 4;
                    if surface == Surface::Cutout && rgba[j + 3] < 48 {
                        continue;
                    }
                    let brightness = weights.dot(lights);
                    for (out, src) in pixels[i * 4..i * 4 + 3].iter_mut().zip(&rgba[j..j + 3]) {
                        *out = (*src as f32 * brightness) as u8;
                    }
                    pixels[i * 4 + 3] = 255;
                    depth[i] = z;
                }
            }
        }
    }
    ensure!(depth.iter().any(|z| z.is_finite()), "empty portrait");
    Ok(pixels)
}
