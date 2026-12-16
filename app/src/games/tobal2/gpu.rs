//! Upload the same decoded PS1 packets used by the native view. Each
//! (texture page, palette) pair has its own tile, including indexed skins.
use super::*;
use crate::Scene;
use kumite_game::tobal2::{fight::EDGE, quest::STAGES};
use kumite_render::{Renderer, SkinVertex, SkinnedModel, StaticVertex, Texture};
use std::sync::Arc;

struct Atlas {
    pixels: Vec<u8>,
    side: usize,
    pages: Vec<(u16, u16)>,
    colors: std::collections::BTreeMap<[u8; 3], usize>,
}
impl Atlas {
    fn load(model: &Model) -> Result<Self> {
        let mut pages = Vec::new();
        for p in model.faces.iter().filter_map(|f| f.page) {
            let key = (p.page, p.clut);
            if !pages.contains(&key) {
                ensure!(pages.len() < 63, "too many PS1 texture pages");
                pages.push(key);
            }
        }
        let side = 256 * (pages.len() + 1).isqrt().max(1).next_power_of_two();
        let side = if (side / 256).pow(2) <= pages.len() { side * 2 } else { side };
        let mut atlas = Self { pixels: vec![255; side * side * 4], side, pages, colors: Default::default() };
        for (i, &(page, clut)) in atlas.pages.iter().enumerate() {
            let [x, y] = atlas.tile(i + 1);
            for v in 0..256 {
                for u in 0..256 {
                    let word = model.mem.texel(page, clut, u as u8, v as u8);
                    let at = ((y + v) * side + x + u) * 4;
                    let pixel = if word == 0 { [0; 4] } else { super::super::raster::shade(word, [128; 3], 0) };
                    atlas.pixels[at..at + 4].copy_from_slice(&pixel);
                }
            }
        }
        Ok(atlas)
    }
    fn tile(&self, n: usize) -> [usize; 2] {
        [n * 256 % self.side, n * 256 / self.side * 256]
    }
    fn uv(&mut self, face: &Polygon, c: &Corner, skin: bool) -> [f32; 2] {
        let p = if let Some(p) = face.page {
            let tile = self.pages.iter().position(|k| *k == (p.page, p.clut)).unwrap_or_default() + 1;
            Vec2::from_array(self.tile(tile).map(|x| x as f32)) + c.uv
        } else if skin {
            let color = c.color.to_array().map(|v| v as u8);
            let next = self.colors.len();
            let id = *self.colors.entry(color).or_insert(next);
            let (x, y) = (id % 128 * 2, id / 128 % 128 * 2);
            for dy in 0..2 {
                for dx in 0..2 {
                    let i = ((y + dy) * self.side + x + dx) * 4;
                    self.pixels[i..i + 3].copy_from_slice(&color);
                }
            }
            Vec2::new(x as f32 + 0.5, y as f32 + 0.5)
        } else {
            Vec2::ONE
        };
        ((p + Vec2::splat(0.5)) / self.side as f32).to_array()
    }
    fn upload(self, r: &Renderer) -> Arc<Texture> {
        r.texture(self.side as u32, self.side as u32, &self.pixels)
    }
}
fn triangulate(ix: &mut Vec<u32>, base: usize, n: usize) {
    let b = base as u32;
    if n == 4 {
        ix.extend([b, b + 1, b + 3, b + 1, b + 2, b + 3]);
    } else {
        ix.extend([b, b + 1, b + 2]);
    }
}
pub(crate) fn skin(r: &Renderer, root: &Path, id: usize) -> Result<SkinnedModel> {
    let m = Body::load(root, id)?.model;
    let mut tex = Atlas::load(&m)?;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for f in &m.faces {
        triangulate(&mut indices, vertices.len(), f.corners.len());
        for c in &f.corners {
            let (joint, pos) = m.vertices[c.index];
            let normal = c.normal.unwrap_or(pos).try_normalize().unwrap_or(Vec3::Y);
            vertices.push(SkinVertex { pos: pos.to_array(), normal: normal.to_array(), uv: tex.uv(f, c, true), joints: [joint as u16, 0, 0, 0], weights: [1., 0., 0., 0.], look: [0., 5., 1., 0.] });
        }
    }
    ensure!(!indices.is_empty(), "empty Tobal 2 model");
    let mut model = r.skinned(&vertices, &indices, indices.len(), [indices.len(); 2], tex.upload(r));
    // The rig scales PS1 units to metres. Use the normalised lighting
    // path, with a native three-light preset even in high-gain VF stages.
    let data = kumite_fs::read(&root.join("raw/0632.bin"))?;
    let light = Lights::read(parts(&data).first().context("Missing Tobal 2 lighting")?)?;
    let dirs = light.directions.transpose();
    r.set_model_light(
        &model,
        Some(kumite_render::StageLight {
            ambient: light.ambient,
            key: light.colors.x_axis,
            toward: dirs.x_axis,
            more: Some([(light.colors.y_axis, dirs.y_axis), (light.colors.z_axis, dirs.z_axis)]),
            fill: Vec3::ZERO,
            material: Vec3::ONE,
            pulse: None,
        }),
    );
    r.set_shadow(&mut model, &vertices, &indices);
    Ok(model)
}
pub(crate) fn arena(r: &Renderer, root: &Path, id: usize) -> Result<Scene> {
    ensure!(STAGES.contains(&id), "unknown Tobal 2 arena");
    let stage = Stage::load(root, id)?;
    let mut scene = Scene::empty(r, root, None, kumite_render::Shadow { toward: kumite_render::DEFAULT_LIGHT, floor: 0., colour: Vec3::ZERO, alpha: Some(0.42), around: None });
    scene.sky_first = true;
    let m = stage.mesh;
    let mut tex = Atlas::load(&m)?;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for f in &m.faces {
        triangulate(&mut indices, vertices.len(), f.corners.len());
        for c in &f.corners {
            let pos = m.vertices[c.index].1 * (EDGE / 1536. * 0.001);
            let color = c.color / if f.page.is_some() { 128. } else { 255. };
            vertices.push(StaticVertex { pos: pos.to_array(), uv: tex.uv(f, c, false), color: color.extend(1.).to_array(), cell: [0.; 4], normal: [0.; 4] });
        }
    }
    ensure!(!indices.is_empty(), "empty Tobal 2 arena");
    scene.statics.push(r.static_mesh(&vertices, &indices, tex.upload(r)));
    // Compose four native 90-degree windows into a seamless turning panorama.
    let mut frame = Frame::new();
    let mut pano = vec![0; W * 4 * H * 4];
    for k in 0..4 {
        stage.sky.draw(&mut frame, -(k as f32) * std::f32::consts::FRAC_PI_2);
        for (j, row) in frame.pixels.as_chunks::<W>().0.iter().enumerate() {
            let offset = (j * 4 + k) * W * 4;
            pano[offset..offset + 4 * W].copy_from_slice(row.as_flattened());
        }
    }
    vertices.clear();
    indices.clear();
    for i in 0..=64 {
        let u = i as f32 / 64.;
        let (x, z) = ((u - 0.125) * std::f32::consts::TAU).sin_cos();
        if i < 64 {
            let b = i * 2;
            indices.extend([b, b + 1, b + 2, b + 2, b + 1, b + 3]);
        }
        for (v, h) in [(0., 0.9), (1., -0.68)] {
            vertices.push(StaticVertex { pos: [x * 48., h * 48., -z * 48.], uv: [u, v], color: [1.; 4], cell: [0.; 4], normal: [0.; 4] });
        }
    }
    scene.sky.push(r.static_mesh(&vertices, &indices, r.texture((W * 4) as u32, H as u32, &pano)));
    Ok(scene)
}
