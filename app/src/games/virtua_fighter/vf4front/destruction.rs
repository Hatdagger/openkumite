//! Authored statue and fence fragments. Buffers are reused; only live events allocate instances.
use super::*;
use kumite_game::virtua_fighter::vf4;
use kumite_game::virtua_fighter::vf4::{
    data::Bank,
    destruction::{MotionObject, Statues},
};
use std::collections::BTreeMap;

struct Source {
    model: Model,
    textures: BTreeMap<usize, Arc<kumite_render::Texture>>,
}
struct Instance {
    group: u32,
    parts: Vec<(usize, StaticMesh)>,
}
impl Source {
    fn instance(&mut self, r: &Renderer, group: u32) -> Instance {
        let parts = self
            .model
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.display == Some(group))
            .map(|(index, p)| {
                let tex = self.textures.entry(index).or_insert_with(|| texture(r, p)).clone();
                let mesh = r.dynamic_mesh(&vertices(p, Mat4::IDENTITY), &p.indices, tex).blended(match p.blend {
                    Blend::Add => 15,
                    Blend::Blend => 14,
                    _ => 0,
                });
                (index, mesh)
            })
            .collect();
        Instance { group, parts }
    }
    fn update(&mut self, r: &Renderer, slot: &mut Option<Instance>, group: u32, matrix: Mat4) {
        if slot.as_ref().is_none_or(|v| v.group != group) {
            *slot = Some(self.instance(r, group));
        }
        if let Some(instance) = slot {
            for (index, mesh) in &mut instance.parts {
                r.update_mesh(mesh, &vertices(&self.model.parts[*index], matrix));
            }
        }
    }
}
fn vertices(p: &kumite_assets::vf4::Part, m: Mat4) -> Vec<StaticVertex> {
    p.vertices.iter().zip(&p.colors).map(|(v, c)| StaticVertex { pos: m.transform_point3(v.pos.into()).to_array(), uv: v.uv, color: *c, cell: [0.0; 4], normal: [0.0; 4] }).collect()
}
struct Fence {
    position: Vec3,
    yaw: f32,
    neighbours: [Vec3; 2],
    post: bool,
    broken: bool,
    age: Option<u32>,
    pieces: Vec<Option<Instance>>,
}
pub(super) struct Destruction {
    bank: Bank,
    lengths: Vec<u32>,
    pub statues: Option<Statues>,
    statue_source: Option<Source>,
    statue_slots: Vec<Option<Instance>>,
    fence_source: Option<Source>,
    fence_motions: Vec<MotionObject>,
    fences: Vec<Fence>,
}
impl Destruction {
    pub fn load(root: &Path, code: &str, floor: f32) -> Result<Option<Self>> {
        if !matches!(code, "ROM" | "YAM") {
            return Ok(None);
        }
        let lights: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("gameplay/dynamic_lights.json"))?)?;
        let statues = if code == "ROM" { Statues::load(&lights["rome"])? } else { None };
        let source = |file: &str| -> Result<Source> { Ok(Source { model: Model::from_glb(&kumite_fs::read(&root.join(file))?)?, textures: BTreeMap::new() }) };
        let statue_source = statues.as_ref().map(|_| source("stages/effects/evoef_rom.glb")).transpose()?;
        let table: serde_json::Value = serde_json::from_slice(&kumite_fs::read(&root.join("gameplay/fences.json"))?)?;
        let stage = &table["stages"][code];
        let fence_motions: Vec<MotionObject> = stage.get("animations").map(|v| serde_json::from_value(v.clone())).transpose()?.unwrap_or_default();
        anyhow::ensure!(fence_motions.is_empty() || fence_motions.len() == 2, "invalid fence animation count");
        let fence_source = if fence_motions.is_empty() { None } else { Some(source(stage["file"].as_str().context("fence bank")?)?) };
        let pos = |entry: &serde_json::Value| -> Result<Vec3> { Ok(Vec3::from(serde_json::from_value::<[f32; 3]>(entry["position"].clone())?) + Vec3::Y * floor) };
        let mut fences = Vec::new();
        if !fence_motions.is_empty() {
            anyhow::ensure!(fence_motions.iter().all(|m| m.groups.len() <= 32 && m.motion < 49), "invalid fence animation");
            for post in [false, true] {
                for i in 0..24 {
                    let entry = &stage[if post { "posts" } else { "panels" }][i];
                    let neighbours = [pos(&stage["panels"][i])?, pos(&stage["panels"][(i + 23) % 24])?];
                    fences.push(Fence {
                        position: pos(entry)?,
                        yaw: entry["yaw"].as_i64().context("fence yaw")? as f32 * std::f32::consts::TAU / 65536.0,
                        neighbours,
                        post,
                        broken: false,
                        age: None,
                        pieces: Vec::new(),
                    });
                }
            }
        }
        let bank = Bank::load(root, "EP")?;
        let lengths = bank.motions.iter().map(|m| m.frames).collect();
        Ok(Some(Self { bank, lengths, statues, statue_source, statue_slots: Vec::new(), fence_source, fence_motions, fences }))
    }
    pub fn step(&mut self, fight: &Fight, camera: &Camera) {
        if let Some(s) = &mut self.statues {
            s.step(fight.round as i32, camera.eye, camera.target, fight.phase == vf4::fight::Phase::Fight, &self.lengths);
        }
        for fence in &mut self.fences {
            let broken = fight.fence_broken(fence.neighbours[0]) && (!fence.post || fight.fence_broken(fence.neighbours[1]));
            if !broken {
                fence.age = None;
                fence.pieces.clear();
            } else if !fence.broken {
                fence.age = Some(0);
            } else if let Some(age) = &mut fence.age {
                *age += 1;
                if *age >= self.lengths[self.fence_motions[usize::from(fence.post)].motion] {
                    fence.age = None;
                    fence.pieces.clear();
                }
            }
            fence.broken = broken;
        }
    }
    pub fn update(&mut self, r: &Renderer, eye: Vec3) {
        if let (Some(s), Some(source)) = (&self.statues, &mut self.statue_source) {
            let mut draw = Vec::new();
            for i in 0..s.data.len() {
                if let Some(g) = s.static_group(i) {
                    draw.push((g, Mat4::IDENTITY));
                }
            }
            if let Some((index, age)) = s.active {
                let statue = &s.data[index];
                if age >= 30 {
                    for m in s.motions.iter().filter(|m| m.mask & statue.mask != 0) {
                        let motion = &self.bank.motions[m.motion];
                        let matrices = vf4::destruction::matrices(motion, (age - 29).min(motion.frames.saturating_sub(1)) as f32);
                        for (group, matrix) in m.groups.iter().zip(matrices) {
                            if *group >= 0 {
                                draw.push((*group as u32, Mat4::from_translation(m.position.into()) * matrix));
                            }
                        }
                    }
                }
                for sequence in &statue.sequences {
                    if let Some(g) = sequence.group_at(age) {
                        draw.push((g, sequence.transform(eye)));
                    }
                }
            }
            self.statue_slots.resize_with(draw.len(), || None);
            for (slot, (group, matrix)) in self.statue_slots.iter_mut().zip(draw) {
                source.update(r, slot, group, matrix);
            }
        }
        if let Some(source) = &mut self.fence_source {
            for fence in &mut self.fences {
                let Some(age) = fence.age else { continue };
                let data = &self.fence_motions[usize::from(fence.post)];
                let matrices = vf4::destruction::matrices(&self.bank.motions[data.motion], age as f32);
                let placement = Mat4::from_translation(fence.position) * Mat4::from_rotation_y(fence.yaw);
                fence.pieces.resize_with(data.groups.len(), || None);
                for (i, group) in data.groups.iter().enumerate() {
                    // efc_fence_mot_disp skips these unused placeholder nodes.
                    let skip = !fence.post && (*group == 171 || data.skip.contains(&i));
                    if *group >= 0 && !skip {
                        source.update(r, &mut fence.pieces[i], *group as u32, placement * matrices[i]);
                    }
                }
            }
        }
    }
    pub fn meshes(&self) -> impl Iterator<Item = &StaticMesh> {
        self.statue_slots.iter().chain(self.fences.iter().flat_map(|f| &f.pieces)).flatten().flat_map(|i| i.parts.iter().map(|(_, mesh)| mesh))
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn status(&self) -> serde_json::Value {
        serde_json::json!({"statue":self.statues.as_ref().and_then(|s| s.active),
            "rubble":self.statues.as_ref().map(|s| &s.broken),
            "fence_fragments":self.fences.iter().filter(|f| f.age.is_some()).count()})
    }
}
