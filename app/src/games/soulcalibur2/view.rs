//! Submit the PS2 draw packets to the shared renderer. Skin on the CPU for
//! now, since the costume rigs exceed the shader's joint palette.
use super::shadow::Shadow;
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
        let mut obj = Self::read(r, root, group, slot, false)?;
        // 316 has only a platform. Its three tile meshes match 302.
        // 398 shares its deck with 370 but lacks the distant corridors.
        // Keep the variants' floors, rims and props in both cases.
        let surroundings = match (group, slot) {
            (3, 316) => Some(302),
            (3, 398) => Some(370),
            _ => None,
        };
        if let Some(source) = surroundings {
            let background = Self::read(r, root, group, source, true)?;
            obj.parts.extend(background.parts);
        }
        Ok(obj)
    }
    fn read(r: &Renderer, root: &Path, group: usize, slot: usize, background: bool) -> Result<Self> {
        let bytes = record(root, group, slot)?;
        let sections = sections(&bytes);
        let data = sections.first().context("missing model")?;
        let images = texture::textures(data)?;
        let model = model::read(data, &images)?;
        let mut points = model.pose(&model::world(&model.joints)?)?;
        if group == 3 {
            for (point, _) in &mut points {
                *point = kumite_game::soulcalibur2::stage_position(slot, *point);
            }
        }
        let mut batches = BTreeMap::new();
        for draw in &model.draws {
            // The platform and lava packets in the US hall model.
            if draw.material == 9 || (background && slot == 302 && matches!(draw.texture, Some(33..=37 | 42 | 43))) {
                continue;
            }
            let indices = &model.indices[draw.indices.clone()];
            let batch = batches.entry((draw.texture, draw.material)).or_insert_with(Vec::new);
            if background && slot == 370 {
                // The variant's side walls stop at 12.5 m either way along
                // the bridge. Keep only packets extending past those ends.
                for face in indices.as_chunks::<3>().0 {
                    if face.iter().any(|&v| points[v as usize].0.x.abs() > 12.5) {
                        batch.extend_from_slice(face);
                    }
                }
            } else {
                batch.extend_from_slice(indices);
            }
        }
        let mut parts = Vec::new();
        let mut ids = vec![u32::MAX; points.len()];
        for ((image, material), mut indices) in batches {
            if indices.is_empty() {
                continue;
            }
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
    fn place(&mut self, r: &Renderer, bones: &[Mat4], shadow: Option<(&mut Shadow, Vec3, &mut Vec<StaticVertex>)>) -> Result<()> {
        let points = self.model.pose(bones)?;
        if let Some((shadow, floor, out)) = shadow {
            shadow.project(&points, &self.model.indices, floor, out);
        }
        for part in &mut self.parts {
            for (vertex, &id) in part.vertices.iter_mut().zip(&part.remap) {
                let (point, normal) = points[id];
                let key = normal.dot(Vec3::new(0.42, 0.78, 0.46));
                let rim = normal.dot(Vec3::new(-0.61, 0.54, -0.58));
                let light = 0.93 + 0.58 * key.max(0.) + 0.22 * rim.max(0.);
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
    shadow: Shadow,
    weapon: Option<Object>,
    weapon_style: Option<usize>,
    root: std::path::PathBuf,
}
impl Player {
    fn load(r: &Renderer, root: &Path, actor: &Actor, outfit: usize) -> Result<Self> {
        let slot = fighter_slot(actor.slot) + outfit;
        let body = Object::upload(r, root, 4, slot)?;
        Ok(Self { body, shadow: Shadow::default(), weapon: None, weapon_style: None, root: root.to_owned() })
    }
    fn pose(&mut self, r: &Renderer, actor: &Actor, shadow_bias: f32, shadows: &mut Vec<StaticVertex>) -> Result<()> {
        let style = actor.style.owner;
        if self.weapon_style != Some(style) {
            self.weapon = if style == 23 { None } else { Some(Object::upload(r, &self.root, 4, fighter_slot(style) + 16)?) };
            self.weapon_style = Some(style);
        }
        let frame = actor.pose();
        let world = Mat4::from_rotation_translation(Quat::from_rotation_y(actor.yaw), actor.position + Vec3::Y * actor.elevation);
        let matrices = frame.matrices(&self.body.model, world)?;
        self.body.place(r, &matrices, Some((&mut self.shadow, world.w_axis.truncate() + Vec3::Y * shadow_bias, shadows)))?;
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
            weapon.place(r, &transforms, None)?;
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
    stage_id: usize,
    stage: Object,
    players: [Player; 2],
}
impl Scene {
    pub fn load(root: &Path, r: &Renderer, stage: Preview, fight: &Fight, outfits: [usize; 2]) -> Result<Self> {
        Ok(Self { stage_id: stage.id, stage: stage.stage, players: [Player::load(r, root, &fight.actors[0], outfits[0])?, Player::load(r, root, &fight.actors[1], outfits[1])?] })
    }
    pub fn draw(&mut self, r: &mut Renderer, fight: &Fight, layer: &mut dyn Overlay) -> Result<()> {
        let [a, b] = fight.actors.each_ref().map(|p| p.position + Vec3::Y * p.elevation);
        let target = (a + b) * 0.5 + Vec3::Y * 1.08;
        let separation = a.distance(b);
        let distance = (3.82 + 0.78 * (separation - 1.6).max(0.)).max((separation + 2.5) / (r.aspect() * 0.72));
        let side = (b - a).cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z);
        // Use a longer lens in the shrine. Preserve the vertical extent as
        // the camera backs away, and keep foreground walls out of the shot.
        let shrine = self.stage_id == 20;
        let (distance, elevation, fov) = if shrine { (distance * 1.52, 0.5, 0.465) } else { (distance, 0.75, 0.66) };
        let mut cam = Camera::new(target + side * distance + Vec3::Y * elevation, target, fov);
        cam.clip = Some(((distance - 4.0).max(0.1), 10000.));
        // The shrine's decorative tiles sit above the collision plane.
        let shadow_bias = if shrine { 0.035 } else { 0.006 };
        let mut shadows = Vec::new();
        for (p, actor) in self.players.iter_mut().zip(&fight.actors) {
            p.pose(r, actor, shadow_bias, &mut shadows)?;
        }
        let mut meshes = Vec::new();
        self.stage.meshes(&mut meshes);
        for p in &self.players {
            p.body.meshes(&mut meshes);
            if let Some(w) = &p.weapon {
                w.meshes(&mut meshes);
            }
        }
        r.set_blob_shadows(shadows);
        r.render_with(&cam, &[], &meshes, &[], None, &[], Some(layer))?;
        Ok(())
    }
}
