use super::*;

pub(super) struct Cloth {
    simulation: kumite_game::virtua_fighter::vf4::cloth::Cloth,
    source: Vec<SkinVertex>,
    mapping: Vec<usize>,
    representatives: Vec<usize>,
    triangles: Vec<[usize; 3]>,
    ready: bool,
}
impl Cloth {
    pub fn new(part: &kumite_assets::vf4::Part, vertices: &[SkinVertex]) -> Option<Self> {
        // d_osage already uses the authored articulated ponytail chain.
        if !part.name.starts_with("d_") || part.name.starts_with("d_osage") {
            return None;
        }
        let mut index = std::collections::BTreeMap::new();
        let mut rest = Vec::new();
        let mut representatives = Vec::new();
        let mut mapping = Vec::new();
        for (i, v) in part.vertices.iter().enumerate() {
            let key = v.pos.map(|v| (v * 100000.0).round() as i32);
            let n = *index.entry(key).or_insert_with(|| {
                let n = rest.len();
                rest.push(Vec3::from(v.pos));
                representatives.push(i);
                n
            });
            mapping.push(n);
        }
        let ymax = rest.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let ymin = rest.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let pins = rest.iter().map(|p| ymax - p.y <= ((ymax - ymin) * 0.07).max(0.005)).collect();
        let triangles: Vec<_> = part.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| mapping[i as usize])).collect();
        let simulation = kumite_game::virtua_fighter::vf4::cloth::Cloth::new(&rest, &triangles, pins)?;
        let mut source = vertices.to_vec();
        for (v, p) in source.iter_mut().zip(&part.vertices) {
            v.pos = p.pos;
        }
        Some(Self { simulation, source, mapping, representatives, triangles, ready: false })
    }
    /// The two authored sides have opposite winding and may have different
    /// vertex order. Share motion by rest position, keeping each side's UVs.
    pub fn mapping_from(&self, front: &Self) -> Option<Vec<usize>> {
        self.representatives.iter().map(|&i| front.representatives.iter().position(|&j| Vec3::from(self.source[i].pos).abs_diff_eq(front.source[j].pos.into(), 0.00001))).collect()
    }
    pub fn positions(&self) -> &[Vec3] {
        &self.simulation.positions
    }
    pub fn follow(&mut self, positions: &[Vec3], mapping: &[usize]) {
        for (p, &i) in self.simulation.positions.iter_mut().zip(mapping) {
            *p = positions[i];
        }
        self.ready = true;
    }
    pub fn step(&mut self, bones: &[Mat4], spheres: &[(Vec3, f32)], floor: f32, frame: u64) {
        let targets: Vec<_> = self
            .representatives
            .iter()
            .map(|&i| {
                let v = &self.source[i];
                v.joints.iter().zip(v.weights).map(|(j, w)| bones.get(*j as usize).copied().unwrap_or(Mat4::IDENTITY).transform_point3(v.pos.into()) * w).sum()
            })
            .collect();
        self.simulation.step(&targets, spheres, floor, frame);
        self.ready = true;
    }
    pub fn upload(&self, r: &Renderer, model: &SkinnedModel, bones: &[Mat4], shadow: Option<(&SkinnedModel, usize)>) {
        if !self.ready {
            return;
        }
        let positions = &self.simulation.positions;
        let mut normals = vec![Vec3::ZERO; positions.len()];
        for &[a, b, c] in &self.triangles {
            let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
            for i in [a, b, c] {
                normals[i] += n;
            }
        }
        // Retain the body's root transform for environment-map lookup and
        // temporal interpolation; only this cloth part uses root-only weights.
        let inverse = bones.first().copied().unwrap_or(Mat4::IDENTITY).inverse();
        let vertices: Vec<_> = self
            .source
            .iter()
            .zip(&self.mapping)
            .map(|(v, &i)| {
                let normal = normals[i].normalize_or(Vec3::Y);
                SkinVertex {
                    pos: inverse.transform_point3(positions[i]).to_array(),
                    normal: inverse.transform_vector3(normal).normalize_or(Vec3::Y).to_array(),
                    joints: [0; 4],
                    weights: [1.0, 0.0, 0.0, 0.0],
                    ..*v
                }
            })
            .collect();
        r.update_vertices(model, 0, &vertices);
        if let Some((model, offset)) = shadow {
            r.update_shadow_vertices(model, offset, &vertices);
        }
    }
}
