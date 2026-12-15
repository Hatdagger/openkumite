//! Receivers use the arena geometry; no reflection leaks beyond its edge.
use super::*;

pub(super) fn receivers(r: &Renderer, code: &str, parts: &[&kumite_assets::vf4::Part], floor: f32) -> Option<StaticMesh> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for part in parts.iter().filter(|p| match code {
        "BAN" | "BAN_OLD" => p.display == Some(3),
        "VIP" => p.name.starts_with("ring_surface"),
        _ => false,
    }) {
        for tri in part.indices.as_chunks::<3>().0 {
            let corners: Vec<_> = tri.iter().map(|&i| &part.vertices[i as usize]).collect();
            // Keep the authored surface; side walls must not become mirrors.
            if corners.iter().any(|v| (v.pos[1] - floor).abs() > 0.4) {
                continue;
            }
            let a = Vec3::from(corners[1].pos) - Vec3::from(corners[0].pos);
            let b = Vec3::from(corners[2].pos) - Vec3::from(corners[0].pos);
            if a.cross(b).normalize_or_zero().y.abs() < 0.8 {
                continue;
            }
            for v in corners {
                indices.push(vertices.len() as u32);
                vertices.push(StaticVertex { pos: [v.pos[0], v.pos[1] + 0.002, v.pos[2]], uv: [0.0; 2], color: [1.0, 1.0, 1.0, 0.38], cell: [0.0; 4], normal: [0.0; 4] });
            }
        }
    }
    (!indices.is_empty()).then(|| r.static_mesh(&vertices, &indices, r.texture(1, 1, &[255; 4])).blended(16))
}

/// WAV's water is a separate 46x46 surface at y=4.3, not its y=4 pool bottom.
pub(super) struct WaterSurface {
    wave: kumite_game::virtua_fighter::vf4::water::Water,
    pub mesh: StaticMesh,
    pub refraction: StaticMesh,
    vertices: Vec<StaticVertex>,
    last: [Vec<Vec3>; 2],
}

impl WaterSurface {
    pub fn load(r: &Renderer, root: &Path, code: &str, floor: f32) -> Result<Option<Self>> {
        if code != "WAV" {
            return Ok(None);
        }
        let Some(wave) = kumite_game::virtua_fighter::vf4::water::Water::load(root)? else {
            return Ok(None);
        };
        let p = &wave.parameters;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for z in 0..p.size {
            for x in 0..p.size {
                vertices.push(StaticVertex {
                    pos: [p.origin + x as f32 * p.step, p.height, p.origin + z as f32 * p.step],
                    uv: [0.0; 2],
                    color: [1.0, 1.0625, 1.125, 40.0 / 128.0],
                    cell: [p.height, floor, 0.8, 1.0],
                    normal: [0.0, 1.0, 0.0, 0.0],
                });
                if x + 1 < p.size && z + 1 < p.size {
                    let i = (z * p.size + x) as u32;
                    let n = p.size as u32;
                    indices.extend([i, i + n, i + 1, i + 1, i + n, i + n + 1]);
                }
            }
        }
        let mesh = r.dynamic_mesh(&vertices, &indices, r.texture(1, 1, &[255; 4])).blended(18);
        let refraction = r.dynamic_mesh(&vertices, &indices, r.texture(1, 1, &[255; 4])).blended(17);
        Ok(Some(Self { wave, mesh, refraction, vertices, last: [Vec::new(), Vec::new()] }))
    }

    pub fn height(&self) -> f32 {
        self.wave.parameters.height
    }

    pub fn step(&mut self, setup: &Setup, fight: &Fight) {
        for side in 0..2 {
            let all = setup.pose(side, &fight.f[side]);
            let pose: Vec<_> = self
                .wave
                .parameters
                .contacts
                .iter()
                .map(|c| setup.fighters[side].joints.iter().position(|j| j.name == c.joint).and_then(|i| all.get(i)).map_or(Vec3::splat(f32::INFINITY), |m| m.w_axis.truncate()))
                .collect();
            let mut contacts = Vec::new();
            for ((p, old), contact) in pose.iter().zip(&self.last[side]).zip(&self.wave.parameters.contacts) {
                let speed = (p.x - old.x).powi(2) + (p.z - old.z).powi(2);
                if p.is_finite() && old.is_finite() && p.y < self.height() + 0.1 + contact.radius && speed >= 0.0001 {
                    contacts.push(*p);
                }
            }
            for p in contacts {
                self.wave.disturb(p.x, p.z);
            }
            self.last[side] = pose;
        }
        self.wave.step();
    }

    pub fn update(&mut self, r: &Renderer) {
        let n = self.wave.parameters.size;
        let heights = &self.wave.heights;
        let step = self.wave.parameters.step;
        for (i, vertex) in self.vertices.iter_mut().enumerate() {
            vertex.pos[1] = self.wave.parameters.height + heights[i];
            let (x, z) = (i % n, i / n);
            let dx = (heights[z * n + (x + 1).min(n - 1)] - heights[z * n + x.saturating_sub(1)]) / (step * 2.0);
            let dz = (heights[(z + 1).min(n - 1) * n + x] - heights[z.saturating_sub(1) * n + x]) / (step * 2.0);
            let normal = Vec3::new(-dx, 1.0, -dz).normalize();
            vertex.normal = [normal.x, normal.y, normal.z, 0.0];
        }
        r.update_mesh(&mut self.mesh, &self.vertices);
        r.update_mesh(&mut self.refraction, &self.vertices);
    }
}

/// Only planar authored mirmap panes can use a planar capture. Curved
/// ornaments remain separate from this path.
pub(super) fn glass_plane(part: &kumite_assets::vf4::Part) -> Option<glam::Vec4> {
    if part.display_flags & 8 == 0 || part.blend != Blend::Blend {
        return None;
    }
    let tri = part.indices.as_chunks::<3>().0.iter().find_map(|t| {
        let a = Vec3::from(part.vertices[t[0] as usize].pos);
        let b = Vec3::from(part.vertices[t[1] as usize].pos);
        let c = Vec3::from(part.vertices[t[2] as usize].pos);
        let n = (b - a).cross(c - a).normalize_or_zero();
        (n.length_squared() > 0.9).then_some((a, n))
    })?;
    let mut plane = tri.1.extend(-tri.0.dot(tri.1));
    if part.vertices.iter().any(|v| plane.dot(Vec3::from(v.pos).extend(1.0)).abs() > 0.01) {
        return None;
    }
    let n = plane.truncate();
    let dominant = n.abs().max_position();
    if n[dominant] < 0.0 {
        plane = -plane;
    }
    Some(plane)
}

pub(super) fn glass(r: &Renderer, part: &kumite_assets::vf4::Part, plane: glam::Vec4) -> StaticMesh {
    let vertices: Vec<_> =
        part.vertices.iter().zip(&part.colors).map(|(v, c)| StaticVertex { pos: v.pos, uv: v.uv, color: *c, cell: [0.0, 0.0, 0.0, -1.0], normal: [plane.x, plane.y, plane.z, 0.0] }).collect();
    r.static_mesh(&vertices, &part.indices, r.texture(1, 1, &[255; 4])).reflecting(plane)
}
