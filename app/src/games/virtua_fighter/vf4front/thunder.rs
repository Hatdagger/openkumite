use super::*;
use std::collections::BTreeMap;

pub(super) struct Thunder {
    pub state: kumite_game::virtua_fighter::vf4::scenery::Thunder,
    skies: BTreeMap<u32, Vec<StaticMesh>>,
    statues: Vec<StaticMesh>,
    bolts: BTreeMap<(usize, usize, u32), Vec<StaticMesh>>,
}
impl Thunder {
    pub fn load(r: &Renderer, root: &Path, code: &str) -> Result<Option<Self>> {
        if code != "ROM" {
            return Ok(None);
        }
        let Some(state) = kumite_game::virtua_fighter::vf4::scenery::Thunder::load(root)? else { return Ok(None) };
        let model = Model::from_glb(&kumite_fs::read(&root.join("stages/effects/evoef_rom.glb"))?)?;
        let table: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("gameplay/dynamic_lights.json"))?)?;
        let statues = if table["rome"]["destruction"].is_null() { state.data.statues.iter().flat_map(|g| meshes(r, &model, *g, Mat4::IDENTITY)).collect() } else { Vec::new() };
        let mut skies = BTreeMap::new();
        for group in std::iter::once(state.data.base_sky).chain(state.data.variants.iter().map(|v| v.sky)) {
            skies.insert(group, meshes(r, &model, group, Mat4::IDENTITY));
        }
        let mut bolts = BTreeMap::new();
        for (v, variant) in state.data.variants.iter().enumerate() {
            for (i, p) in variant.bolts.iter().enumerate() {
                let a = p.angles.map(|a| a as f32 * std::f32::consts::TAU / 65536.0);
                let transform =
                    Mat4::from_translation(Vec3::from(p.position)) * Mat4::from_rotation_z(a[2]) * Mat4::from_rotation_y(a[1]) * Mat4::from_rotation_x(a[0]) * Mat4::from_scale(Vec3::from(p.scale));
                for group in std::iter::once(p.group).chain(state.data.afterimages.iter().copied()) {
                    bolts.entry((v, i, group)).or_insert_with(|| meshes(r, &model, group, transform));
                }
            }
        }
        Ok(Some(Self { state, skies, bolts, statues }))
    }
    pub fn meshes(&self) -> impl Iterator<Item = &StaticMesh> {
        self.statues.iter().chain(self.skies.get(&self.state.sky).into_iter().flatten()).chain(self.state.bolts().flat_map(|(p, g)| {
            let i = self.state.data.variants[self.state.variant].bolts.iter().position(|v| std::ptr::eq(v, p)).unwrap_or(0);
            self.bolts.get(&(self.state.variant, i, g)).into_iter().flatten()
        }))
    }
}
fn meshes(r: &Renderer, model: &Model, group: u32, transform: Mat4) -> Vec<StaticMesh> {
    model
        .parts
        .iter()
        .filter(|p| p.display == Some(group))
        .map(|p| {
            let vertices: Vec<_> = p
                .vertices
                .iter()
                .zip(&p.colors)
                .map(|(v, c)| StaticVertex { pos: transform.transform_point3(Vec3::from(v.pos)).to_array(), uv: v.uv, color: *c, cell: [0.0; 4], normal: [0.0; 4] })
                .collect();
            r.static_mesh(&vertices, &p.indices, texture(r, p)).blended(match p.blend {
                Blend::Add => 15,
                Blend::Blend => 14,
                _ => 0,
            })
        })
        .collect()
}
