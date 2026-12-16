//! Draw the local disc meshes through OpenKumite's shared renderer.
use anyhow::{ensure, Context, Result};
use glam::{Vec2, Vec3};
use kumite_game::tobal2::{
    fight::{Fight, Fighter},
    rig::{self, SCALE},
};
use kumite_render::{Camera, Overlay, Renderer, StaticMesh, StaticVertex};
use ok_tobal2_converter::{
    blocks::parts,
    geometry::{Dimensions, Geometry},
    texture::{self, Texture},
};
use std::{collections::BTreeMap, path::Path};

fn vertex(pos: Vec3, uv: [f32; 2], rgb: Vec3) -> StaticVertex {
    StaticVertex { pos: pos.to_array(), uv, color: rgb.extend(1.).to_array(), normal: [0.; 4], cell: [0.; 4] }
}
#[derive(Default)]
struct Batch {
    indices: Vec<u32>,
    vertices: Vec<StaticVertex>,
    source: Vec<usize>,
}
impl Batch {
    fn polygon(&mut self, corners: &[usize], points: &[Vec3], uv: &[[f32; 2]; 4], color: [Vec3; 4]) {
        let first = self.vertices.len() as u32;
        for (j, &k) in corners.iter().enumerate() {
            self.vertices.push(vertex(points[k], uv[j], color[j]));
            self.source.push(k);
            if j > 1 {
                self.indices.extend([first, first + j as u32 - 1, first + j as u32])
            }
        }
    }
}
struct Surface {
    mesh: StaticMesh,
    source: Vec<usize>,
    verts: Vec<StaticVertex>,
    base: Vec<[f32; 4]>,
    counts: Vec<usize>,
}

fn pixels(r: &Renderer, t: &Texture<'_>, palette: usize) -> Result<std::sync::Arc<kumite_render::Texture>> {
    let rgba = t.rgba(palette).context("Invalid Tobal 2 texture")?;
    Ok(r.texture(t.width as u32, t.height as u32, &rgba))
}

fn surfaces(r: &Renderer, g: &Geometry<'_>, tex: &[(usize, Texture<'_>)], points: &[Vec3], fighter: bool) -> Result<Vec<Surface>> {
    let mut groups = BTreeMap::<_, (Batch, Vec<usize>)>::new();
    for face in &g.faces {
        let mapping = texture::resolve(face, tex);
        let group = mapping.as_ref().map(|m| (m.texture, m.palette));
        let (batch, counts) = groups.entry(group).or_default();
        let mut uv = [[0.; 2]; 4];
        let mut color = [Vec3::ONE; 4];
        if let Some(mapping) = mapping {
            let t = &tex[mapping.texture].1;
            for (v, [x, y]) in uv.iter_mut().zip(mapping.uv) {
                *v = [(x as f32 + 0.5) / t.width as f32, (y as f32 + 0.5) / t.height as f32]
            }
        } else if fighter {
            for (c, &idx) in color.iter_mut().zip(face.indices()) {
                if let Some(rgb) = face.color.or(g.vertices[idx].color) {
                    *c = Vec3::from_array(rgb.map(f32::from)) / 255.;
                }
            }
        }
        batch.polygon(face.indices(), points, &uv, color);
        counts.push(face.indices().len());
    }
    groups
        .into_iter()
        .map(|(key, (b, counts))| {
            let texture = if let Some((i, p)) = key { pixels(r, &tex[i].1, p)? } else { r.texture(1, 1, &[255; 4]) };
            let mesh = if fighter { r.dynamic_mesh(&b.vertices, &b.indices, texture) } else { r.static_mesh(&b.vertices, &b.indices, texture) };
            let base = b.vertices.iter().map(|v| v.color).collect();
            Ok(Surface { mesh, source: b.source, verts: b.vertices, base, counts })
        })
        .collect()
}

struct Body {
    rig: Dimensions,
    local: Vec<(usize, Vec3)>,
    points: Vec<Vec3>,
    batches: Vec<Surface>,
}
impl Body {
    fn load(r: &Renderer, root: &Path, index: usize) -> Result<Self> {
        let id = [14, 20][index];
        let read = |j| kumite_fs::read(&root.join(format!("parts/{id:04}_{j:03}.bin")));
        let (bytes, images) = (read(0)?, read(2)?);
        let (rig, g) = Geometry::fighter(&bytes).context("Invalid fighter mesh")?;
        let tex: Vec<_> = texture::uploads(&images).context("Invalid costumes")?.into_iter().enumerate().map(|(i, (_, _, t))| (i, t)).collect();
        ensure!(g.vertices.iter().all(|v| v.bone < 65), "Invalid fighter joint");
        let local: Vec<_> = g.vertices.iter().map(|v| (v.bone, Vec3::from_array(v.position.map(|x| x as f32)))).collect();
        let points = local.iter().map(|&(_, v)| v).collect::<Vec<_>>();
        let batches = surfaces(r, &g, &tex, &points, true)?;
        Ok(Self { rig, local, points, batches })
    }
    fn update(&mut self, r: &Renderer, p: &Fighter) {
        let joint = rig::solve(p, &self.rig);
        for (v, &(bone, local)) in self.points.iter_mut().zip(&self.local) {
            *v = joint[bone].transform_point3(local) * SCALE;
        }
        for batch in &mut self.batches {
            let mut start = 0;
            for &n in &batch.counts {
                let ids = &batch.source[start..start + n];
                let [a, b, c] = [0, 1, 2].map(|j| self.points[ids[j]]);
                let normal = (b - a).cross(c - a).normalize_or_zero();
                let light = 0.64 + 0.45 * normal.dot(Vec3::new(0.44, 0.8, 0.4)).abs();
                for (j, &k) in ids.iter().enumerate() {
                    let v = &mut batch.verts[start + j];
                    v.pos = self.points[k].to_array();
                    let base = batch.base[start + j];
                    v.color = [base[0] * light, base[1] * light, base[2] * light, 1.];
                }
                start += n;
            }
            r.update_mesh(&mut batch.mesh, &batch.verts);
        }
    }
}

pub struct Scene {
    bodies: [Body; 2],
    arena: Vec<Surface>,
    background: Vec<StaticMesh>,
    shadows: [StaticMesh; 2],
    focus: Vec3,
    distance: f32,
    direction: Vec3,
    initialized: bool,
}
fn quad(center: Vec3, x: Vec3, y: Vec3, c: Vec3) -> [StaticVertex; 4] {
    [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|[s, t]| vertex(center + x * (2. * s - 1.) + y * (1. - 2. * t), [s, t], c))
}
const QUAD: [u32; 6] = [0, 1, 2, 0, 2, 3];
impl Scene {
    pub fn new(r: &Renderer, root: &Path) -> Result<Self> {
        let body = |i| Body::load(r, root, i);
        let bodies = [body(0)?, body(1)?];
        let bytes = kumite_fs::read(&root.join("raw/0632.bin"))?;
        let g = Geometry::arena(&parts(&bytes)).context("Invalid Tobal 2 arena")?;
        let points: Vec<_> = g.vertices.iter().map(|v| Vec3::from_array(v.position.map(|x| x as f32)) * (4. * SCALE)).collect();
        let tex: Vec<_> = texture::scan(&bytes).collect();
        let arena = surfaces(r, &g, &tex, &points, false)?;
        let mut background = vec![];
        // Wrap the four matching panorama strips around the ring.
        for (j, i) in [5, 6, 7, 8].into_iter().enumerate() {
            let t = &tex.get(i).context("Missing mountain sky")?.1;
            let image = pixels(r, t, 0)?;
            let mut verts = Vec::new();
            let mut indices = Vec::new();
            for col in 0..=16 {
                let u = col as f32 / 16.;
                let angle = (j as f32 + u - 2.) * std::f32::consts::FRAC_PI_2;
                let pos = Vec3::new(angle.sin(), 0., -angle.cos()) * 24.;
                for (v, y) in [(0., 11.), (1., -11.)] {
                    verts.push(vertex(pos + Vec3::Y * y, [u, v], Vec3::ONE));
                }
                if col != 16 {
                    let n = 2 * col;
                    indices.extend([n, n + 2, n + 3, n, n + 3, n + 1]);
                }
            }
            background.push(r.static_mesh(&verts, &indices, image));
        }
        let mut shadow = vec![];
        for j in 0..64 {
            for i in 0..64 {
                let d = Vec2::new(i as f32 - 31.5, j as f32 - 31.5).length() / 32.;
                shadow.extend([29, 31, 49, (146. * (1. - d * d).max(0.)) as u8])
            }
        }
        let stamp = r.texture(64, 64, &shadow);
        let shadows = std::array::from_fn(|_| {
            let mesh = r.dynamic_mesh(&quad(Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::ONE), &QUAD, stamp.clone());
            mesh.blended(1)
        });
        Ok(Self { bodies, arena, background, shadows, focus: Vec3::Y * 0.93, distance: 4.35, direction: Vec3::Z, initialized: false })
    }
    pub fn camera(&mut self, f: &Fight, size: [u32; 2]) -> Camera {
        let [a, b] = f.players.each_ref().map(|p| Vec3::new(p.pos.x, 0., p.pos.y) * SCALE);
        let follow = if self.initialized { 0.18 } else { 1. };
        self.initialized = true;
        self.focus = self.focus.lerp((a + b) * 0.5 + Vec3::Y * 0.94, follow);
        let aspect = size[0].max(1) as f32 / size[1].max(1) as f32;
        let dist = ((a - b).length() + 2.0) / (aspect * 0.63);
        self.distance += (dist.max(4.1) - self.distance) * follow;
        // Keep P1 on the left as the fighters circle the arena.
        let direction = (b - a).cross(Vec3::Y).try_normalize().unwrap_or(self.direction);
        self.direction = self.direction.lerp(direction, follow).try_normalize().unwrap_or(direction);
        Camera::new(self.focus + Vec3::Y * 0.68 + self.direction * self.distance, self.focus, 0.665)
    }
    pub fn draw(&mut self, r: &mut Renderer, f: &Fight, cam: &Camera, hud: &mut dyn Overlay) -> Result<()> {
        for (i, p) in f.players.iter().enumerate() {
            self.bodies[i].update(r, p);
            let foot = Vec3::new(p.pos.x * SCALE, 0.008, p.pos.y * SCALE);
            r.update_mesh(&mut self.shadows[i], &quad(foot, Vec3::X * 0.65, Vec3::Z * 0.46, Vec3::ONE));
        }
        let meshes: Vec<_> = self.background.iter().chain(self.arena.iter().map(|s| &s.mesh)).chain(self.bodies.iter().flat_map(|b| b.batches.iter().map(|s| &s.mesh))).chain(&self.shadows).collect();
        r.render_with(cam, &[], &meshes, &[], None, &[], Some(hud))?;
        Ok(())
    }
}
