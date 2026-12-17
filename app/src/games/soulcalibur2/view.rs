//! Submit the PS2 draw packets to the shared renderer. Skin on the CPU for
//! now, since the costume rigs exceed the shader's joint palette.
use super::effects::Effects;
use super::light::{self, Lighting, Patch};
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Vec3};
use kumite_game::soulcalibur2::{data::record, feet::Feet, Action, Actor, Fight};
use kumite_render::{Camera, Overlay, Renderer, Shadow, StaticMesh, StaticVertex, Surface};
use ok_soulcalibur2_converter::{
    archive::sections,
    fighter_slot,
    model::{self, Model},
    texture,
};
use std::{collections::BTreeMap, path::Path};

// Exclude the tiles themselves from the mirrored image. The top faces
// sit at 25 mm and have small variations across the bevels.
const SHRINE_REFLECTION_PLANE: f32 = 0.030;

struct Part {
    mesh: StaticMesh,
    remap: Vec<usize>,
    vertices: Vec<StaticVertex>,
}
struct Object {
    model: Model,
    floor: Vec<Patch>,
    parts: Vec<Part>,
}
impl Object {
    fn actor(r: &Renderer, root: &Path, slot: usize, weapon: bool) -> Result<Self> {
        Self::read(r, &sections(&record(root, 4, slot)?), 4, slot, false, weapon)
    }
    fn read(r: &Renderer, sections: &[&[u8]], group: usize, slot: usize, background: bool, weapon: bool) -> Result<Self> {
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
        let mut floor = Vec::new();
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
            let pixels = tex.map(|t| t.decode());
            let surface = model::surface(group, slot, image, material, pixels.as_deref());
            if surface == model::Surface::Omit {
                continue;
            }
            // Preserve the secondary intensity channel on solid materials.
            // It controls the specular response independently of coverage.
            let solid = surface == model::Surface::Opaque;
            let response = match (group, weapon, solid) {
                // Only the two polished tile sheets in the shrine. The
                // grout, steps and blue inlays retain their own finish.
                (3, _, _) if slot == 20 && matches!(image, Some(30 | 32)) => [0., 1., 0., 0.64],
                (3, _, true) => [0.32, 28., 1., 0.],
                (3, _, false) => [0., 1., 0., 0.],
                (_, true, _) => [0.72, 56., if solid { 1. } else { 0. }, 0.],
                (_, _, true) => [0.29, 36., 1., 0.],
                _ => [0.07, 18., 0., 0.],
            };
            for v in &mut vertices {
                v.cell = response;
            }
            if group == 3 && !background {
                floor.extend(indices.as_chunks::<3>().0.iter().filter_map(|face| {
                    let tri = face.map(|i| &vertices[i as usize]);
                    Patch::new(tri.map(|v| Vec3::from_array(v.pos)), tri.map(|v| Vec3::from_slice(&v.color)))
                }));
            }
            let tex = if let (Some(t), Some(rgba)) = (tex, pixels) {
                if solid {
                    r.texture_gloss(t.w, t.h, &rgba)
                } else {
                    r.texture_filtered(t.w, t.h, &rgba)
                }
            } else {
                r.texture(1, 1, &[255; 4])
            };
            let mesh = if group == 3 { r.static_mesh(&vertices, &indices, tex).lit_surface(Surface::Scenery) } else { r.dynamic_mesh(&vertices, &indices, tex).lit_surface(Surface::Actor) };
            parts.push(Part { mesh, vertices, remap });
        }
        ensure!(!parts.is_empty(), "empty model {group}/{slot}");
        Ok(Self { model, parts, floor })
    }
    fn place(&mut self, r: &Renderer, bones: &[Mat4], exposure: f32) -> Result<()> {
        let points = self.model.pose(bones)?;
        for part in &mut self.parts {
            for (vertex, &id) in part.vertices.iter_mut().zip(&part.remap) {
                let (point, normal) = points[id];
                vertex.pos = point.to_array();
                vertex.normal = normal.extend(0.).to_array();
                vertex.cell[3] = exposure;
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
    feet: Feet,
    body: Object,
    weapon: Option<Object>,
    weapon_style: Option<usize>,
    root: std::path::PathBuf,
}
impl Player {
    fn load(r: &Renderer, root: &Path, actor: &Actor, outfit: usize) -> Result<Self> {
        let slot = fighter_slot(actor.slot) + outfit;
        let body = Object::actor(r, root, slot, false)?;
        Ok(Self { feet: Feet::new(&body.model), body, weapon: None, weapon_style: None, root: root.to_owned() })
    }
    fn pose(&mut self, r: &Renderer, actor: &Actor, floor: &[Patch], fight: &Fight) -> Result<()> {
        let style = actor.style.owner;
        if self.weapon_style != Some(style) {
            self.weapon = if style == 23 { None } else { Some(Object::actor(r, &self.root, fighter_slot(style) + 16, true)?) };
            self.weapon_style = Some(style);
        }
        let frame = actor.pose();
        let mut world = actor.world();
        let mut matrices = frame.matrices(&self.body.model, world)?;
        let forward = world.z_axis.truncate();
        let resting = matches!(actor.action, Action::Idle | Action::Guard | Action::Crouch);
        let lift = self.feet.plant(&self.body.model, &mut matrices, actor.elevation, forward, resting, |p| {
            let y = fight.floor_height(p)?;
            Some(light::surface(floor, Vec3::new(p.x, y, p.z)).map_or(y, |(height, _)| height))
        });
        world.w_axis.y += lift;
        let exposure = light::exposure(floor, actor.position + Vec3::Y * actor.elevation);
        self.body.place(r, &matrices, exposure)?;
        if let Some(weapon) = &mut self.weapon {
            let mut transforms = frame.weapon_matrices(&actor.style, &weapon.model, world, &matrices)?;
            if transforms.is_empty() {
                transforms.push(world)
            }
            weapon.place(r, &transforms, exposure)?;
        }
        Ok(())
    }
}
pub struct Preview {
    pub id: usize,
    stage: Object,
    light: Lighting,
    polished: bool,
}
impl Preview {
    pub fn load(root: &Path, r: &Renderer, id: usize, polished: bool) -> Result<Self> {
        let bytes = record(root, 3, id)?;
        let parts = sections(&bytes);
        let light = Lighting::read(id, parts.get(2).copied().unwrap_or_default());
        let mut stage = Object::read(r, &parts, 3, id, false, false)?;
        // 316 shares its surroundings with 302. 398 shares corridors with 370.
        // Keep the variants' own platforms and lights.
        let surroundings = match id {
            316 => Some(302),
            398 => Some(370),
            _ => None,
        };
        if let Some(source) = surroundings {
            let bytes = record(root, 3, source)?;
            let background = Object::read(r, &sections(&bytes), 3, source, true, false)?;
            stage.parts.extend(background.parts);
        }
        Ok(Self { id, stage, light, polished })
    }
    fn lighting(&self, camera: &mut Camera) {
        let light = self.light.stage_light();
        camera.light = Some(light);
        camera.reflection = (self.polished && self.id == 20).then_some(SHRINE_REFLECTION_PLANE);
        // A restrained colour wash past the fighters, tied to the ambient light.
        let tint = (light.ambient * Vec3::new(0.83, 0.91, 1.)).to_array();
        let distance = camera.eye.distance(camera.target);
        camera.fog = Some((tint, [255. + distance * 4.0, -0.004, 218.]));
    }
    pub fn draw(&self, r: &mut Renderer, tick: usize, layer: &mut dyn Overlay) -> Result<()> {
        let (sin, cos) = (tick as f32 * 0.003).sin_cos();
        let mut camera = Camera::new(Vec3::new(4.3 * sin, 2.1, 4.3 * cos), Vec3::Y * 0.85, 0.86);
        camera.gamma = true;
        self.lighting(&mut camera);
        camera.clip = Some((0.1, 10000.));
        let mut meshes = vec![];
        self.stage.meshes(&mut meshes);
        r.render_with(&camera, &[], &meshes, &[], None, &[], Some(layer))?;
        Ok(())
    }
}
pub struct Scene {
    arena: Preview,
    players: [Player; 2],
    pub effects: Effects,
}
impl Scene {
    pub fn load(root: &Path, r: &Renderer, stage: Preview, fight: &Fight, outfits: [usize; 2]) -> Result<Self> {
        Ok(Self { arena: stage, effects: Effects::load(root, r)?, players: [Player::load(r, root, &fight.actors[0], outfits[0])?, Player::load(r, root, &fight.actors[1], outfits[1])?] })
    }
    pub fn prepare(&mut self, r: &Renderer, fight: &Fight) -> Result<Camera> {
        let [a, b] = fight.actors.each_ref().map(|p| p.position + Vec3::Y * p.elevation);
        let target = (a + b) * 0.5 + Vec3::Y * 1.08;
        let separation = a.distance(b);
        let distance = (3.82 + 0.78 * (separation - 1.6).max(0.)).max((separation + 2.5) / (r.aspect() * 0.72));
        let side = (b - a).cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z);
        // Use a longer lens in the shrine. Preserve the vertical extent as
        // the camera backs away, and keep foreground walls out of the shot.
        let shrine = self.arena.id == 20;
        let (distance, elevation, fov) = if shrine { (distance * 1.52, 0.5, 0.465) } else { (distance, 0.75, 0.66) };
        let eye = target + side * distance + Vec3::Y * elevation;
        let mut cam = Camera::new(eye, target, fov);
        cam.gamma = true;
        cam.clip = Some(((distance - 4.0).max(0.1), 10000.));
        self.arena.lighting(&mut cam);
        let slope = self.arena.light.slope();
        cam.shadow = Some(Shadow { toward: Vec3::new(slope.x, 1., slope.y), floor: a.y.min(b.y), colour: Vec3::ZERO, alpha: Some(0.44), around: Some([a, b]) });
        self.effects.begin();
        for (i, p) in self.players.iter_mut().enumerate() {
            let actor = &fight.actors[i];
            p.pose(r, actor, &self.arena.stage.floor, fight)?;
            if let Some(hit) = &fight.impacts[i] {
                self.effects.contact(i, hit, &p.body.model, &mut cam, r.aspect())?;
            }
            if fight.finished < 5
                && let Action::Strike(id) = actor.action
                && actor.style.strikes[id].limb & 0x10 != 0
            {
                self.effects.trail(actor, fight.finished);
            }
        }
        Ok(cam)
    }
    pub fn draw(&self, r: &mut Renderer, cam: &Camera, layer: &mut dyn Overlay) -> Result<()> {
        let mut meshes = Vec::new();
        self.arena.stage.meshes(&mut meshes);
        for p in &self.players {
            p.body.meshes(&mut meshes);
            if let Some(w) = &p.weapon {
                w.meshes(&mut meshes);
            }
        }
        r.render_with(cam, &[], &meshes, &[], self.effects.particles().as_ref(), &[], Some(layer))?;
        Ok(())
    }
}
