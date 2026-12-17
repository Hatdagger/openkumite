//! Submit the PS2 draw packets to the shared renderer. Skin on the CPU for
//! now, since the costume rigs exceed the shader's joint palette.
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Quat, Vec3};
use kumite_game::soulcalibur2::{data::record, Actor, Fight};
use kumite_render::{Camera, Overlay, Renderer, StaticMesh, StaticVertex};
use ok_soulcalibur2_converter::{
    archive::sections,
    fighter_slot,
    model::{self, Model},
    texture,
};
use std::{collections::BTreeMap, path::Path};

struct Part {
    mesh: StaticMesh,
    remap: Vec<usize>,
    vertices: Vec<StaticVertex>,
}
struct Object {
    model: Model,
    parts: Vec<Part>,
}
impl Object {
    fn upload(r: &Renderer, root: &Path, group: usize, slot: usize) -> Result<Self> {
        let bytes = record(root, group, slot)?;
        let sections = sections(&bytes);
        let data = sections.first().context("missing model")?;
        let images = texture::textures(data)?;
        let model = model::read(data, &images)?;
        let points = model.pose(&model::world(&model.joints)?)?;
        let mut batches = BTreeMap::new();
        for draw in &model.draws {
            if draw.material == 9 {
                continue;
            }
            batches.entry((draw.texture, draw.material)).or_insert_with(Vec::new).extend_from_slice(&model.indices[draw.indices.clone()]);
        }
        let mut parts = Vec::new();
        let mut ids = vec![u32::MAX; points.len()];
        for ((image, material), mut indices) in batches {
            let mut remap = Vec::new();
            let mut vertices = Vec::new();
            for i in &mut indices {
                let id = *i as usize;
                if ids[id] == u32::MAX {
                    ids[id] = vertices.len() as u32;
                    remap.push(id);
                    let v = &model.vertices[id];
                    vertices.push(StaticVertex { pos: points[id].0.to_array(), uv: v.uv.to_array(), color: v.color.to_array(), cell: [0.; 4], normal: [0.; 4] });
                }
                *i = ids[id];
            }
            for &i in &remap {
                ids[i] = u32::MAX;
            }
            let tex = image.and_then(|id| images.iter().find(|t| t.index == id));
            let mut pixels = tex.map(|t| t.decode());
            match model::diffuse(group == 3, material, pixels.as_deref()) {
                model::Surface::Omit => continue,
                model::Surface::Opaque => {
                    if let Some(rgba) = &mut pixels {
                        for a in rgba.iter_mut().skip(3).step_by(4) {
                            *a = 255;
                        }
                    }
                }
                model::Surface::Cutout => {}
            }
            let tex = if let (Some(t), Some(rgba)) = (tex, pixels) { r.texture_smooth_tiled(t.w, t.h, &rgba) } else { r.texture(1, 1, &[255; 4]) };
            let mesh = if group == 3 { r.static_mesh(&vertices, &indices, tex) } else { r.dynamic_mesh(&vertices, &indices, tex) };
            parts.push(Part { mesh, vertices, remap });
        }
        ensure!(!parts.is_empty(), "empty model {group}/{slot}");
        Ok(Self { model, parts })
    }
    fn place(&mut self, r: &Renderer, bones: &[Mat4]) -> Result<()> {
        let points = self.model.pose(bones)?;
        for part in &mut self.parts {
            for (vertex, &id) in part.vertices.iter_mut().zip(&part.remap) {
                let (point, normal) = points[id];
                let light = (0.84 + 0.46 * normal.dot(Vec3::new(0.35, 0.75, 0.56))).clamp(0.62, 1.24);
                vertex.pos = point.to_array();
                vertex.color = (self.model.vertices[id].color.truncate() * light).extend(1.).to_array();
            }
            r.update_mesh(&mut part.mesh, &part.vertices);
        }
        Ok(())
    }
    fn meshes<'a>(&'a self, list: &mut Vec<&'a StaticMesh>) {
        list.extend(self.parts.iter().map(|p| &p.mesh))
    }
}
struct Player {
    body: Object,
    weapon: Option<Object>,
    weapon_style: Option<usize>,
    root: std::path::PathBuf,
}
impl Player {
    fn load(r: &Renderer, root: &Path, actor: &Actor) -> Result<Self> {
        let slot = fighter_slot(actor.slot);
        let body = Object::upload(r, root, 4, slot)?;
        Ok(Self { body, weapon: None, weapon_style: None, root: root.to_owned() })
    }
    fn pose(&mut self, r: &Renderer, actor: &Actor) -> Result<()> {
        let style = actor.style.owner;
        if self.weapon_style != Some(style) {
            self.weapon = if style == 23 { None } else { Some(Object::upload(r, &self.root, 4, fighter_slot(style) + 16)?) };
            self.weapon_style = Some(style);
        }
        let frame = actor.pose();
        let world = Mat4::from_rotation_translation(Quat::from_rotation_y(actor.yaw), actor.position + Vec3::Y * actor.elevation);
        let matrices = frame.matrices(&self.body.model, world)?;
        self.body.place(r, &matrices)?;
        if let Some(weapon) = &mut self.weapon {
            let mut transforms = Vec::new();
            for (id, joint) in weapon.model.joints.iter().enumerate() {
                let side = id % 2;
                let palm = matrices.get([7, 11][side]).context("missing weapon attachment")?;
                let (p, q) = frame.weapons[side].unwrap_or((Vec3::new(0.06, 0.03, 0.), Quat::from_rotation_y(-1.2)));
                let m = if let Some(parent) = joint.parent { *transforms.get(parent).context("invalid weapon rig")? } else { *palm * Mat4::from_rotation_translation(q, p) };
                transforms.push(m * joint.local());
            }
            if transforms.is_empty() {
                transforms.push(world)
            }
            weapon.place(r, &transforms)?;
        }
        Ok(())
    }
}
pub struct Preview {
    pub id: usize,
    stage: Object,
}
impl Preview {
    pub fn load(root: &Path, r: &Renderer, id: usize) -> Result<Self> {
        Ok(Self { id, stage: Object::upload(r, root, 3, id)? })
    }
    pub fn draw(&self, r: &mut Renderer, tick: usize, layer: &mut dyn Overlay) -> Result<()> {
        let (sin, cos) = (tick as f32 * 0.003).sin_cos();
        let mut camera = Camera::new(Vec3::new(4.3 * sin, 2.1, 4.3 * cos), Vec3::Y * 0.85, 0.86);
        camera.clip = Some((0.1, 10000.));
        let mut meshes = vec![];
        self.stage.meshes(&mut meshes);
        r.render_with(&camera, &[], &meshes, &[], None, &[], Some(layer))?;
        Ok(())
    }
}
pub struct Scene {
    stage: Object,
    players: [Player; 2],
}
impl Scene {
    pub fn load(root: &Path, r: &Renderer, stage: Preview, fight: &Fight) -> Result<Self> {
        Ok(Self { stage: stage.stage, players: [Player::load(r, root, &fight.actors[0])?, Player::load(r, root, &fight.actors[1])?] })
    }
    pub fn draw(&mut self, r: &mut Renderer, fight: &Fight, layer: &mut dyn Overlay) -> Result<()> {
        let [a, b] = fight.actors.each_ref().map(|p| p.position + Vec3::Y * p.elevation);
        let target = (a + b) * 0.5 + Vec3::Y * 0.96;
        let distance = (3.5 + 0.46 * (a.distance(b) - 2.5).max(0.)).max((a.distance(b) + 2.6) / (r.aspect() * 0.72));
        let side = (b - a).cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z);
        let mut cam = Camera::new(target + side * distance + Vec3::Y * 0.49, target, 0.66);
        cam.clip = Some((0.1, 10000.));
        for (p, actor) in self.players.iter_mut().zip(&fight.actors) {
            p.pose(r, actor)?;
        }
        let mut meshes = Vec::new();
        self.stage.meshes(&mut meshes);
        for p in &self.players {
            p.body.meshes(&mut meshes);
            if let Some(w) = &p.weapon {
                w.meshes(&mut meshes);
            }
        }
        let mut shadows = Vec::with_capacity(2 * 16 * 3);
        for pos in [a, b] {
            let vertex =
                |offset: Vec3, amount: f32| StaticVertex { pos: (pos + offset + Vec3::Y * 0.004).to_array(), color: [amount, amount, amount, 1.], normal: [0.; 4], cell: [0.; 4], uv: [0.; 2] };
            let rim = |i: usize| {
                let (s, c) = (i as f32 * std::f32::consts::TAU / 16.).sin_cos();
                vertex(Vec3::new(c * 0.78, 0., s * 0.48), 0.)
            };
            for i in 0..16 {
                shadows.extend([vertex(Vec3::ZERO, 0.48), rim(i + 1), rim(i)]);
            }
        }
        r.set_blob_shadows(shadows);
        r.render_with(&cam, &[], &meshes, &[], None, &[], Some(layer))?;
        Ok(())
    }
}
