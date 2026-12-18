//! Submit the PS2 draw packets to the shared renderer. Skin on the CPU for
//! now, since the costume rigs exceed the shader's joint palette.
use super::effects::Effects;
use super::hair::Hair;
use super::light::{self, Lighting, Patch};
use super::performance::Framing;
use super::{Cut, Shot};
use anyhow::{ensure, Context, Result};
use glam::{Mat4, Quat, Vec3};
use kumite_game::soulcalibur2::{data::record, feet::Feet, hands::Hands, Action, Actor, Fight};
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

// Keep the material separate from the texture. Characters can reuse an
// image on a solid panel, a masked edge, and a polished accessory.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Finish {
    strength: u8,
    focus: u8,
    skin: bool,
}
impl Finish {
    fn read(light: model::Lighting) -> Self {
        let a = light.ambient;
        let specular = light.specular.dot(Vec3::new(0.30, 0.59, 0.11)).clamp(0., 1.);
        // The costume packets do not name their materials. The exposed skin
        // pass uses warm ambient RGB, a broad lobe and low specular intensity.
        // Hair cards and metal reuse warm tones with much tighter highlights.
        let skin = a.x > a.y + 0.006 && a.y >= a.z && a.z > 0.01 && light.focus < 6. && specular < 0.4;
        let strength = if skin { 0.03 + 0.12 * specular } else { 0.025 + 0.81 * specular };
        let focus = if skin { 13. } else { (light.focus * 4.2).clamp(10., 84.) };
        Self { strength: (strength * 255.).round() as u8, focus: focus.round() as u8, skin }
    }
    fn response(self, solid: bool) -> [f32; 4] {
        [
            self.strength as f32 / 255.,
            self.focus as f32,
            if !solid {
                0.
            } else if self.skin {
                2.
            } else {
                1.
            },
            0.,
        ]
    }
}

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
            let costume = group == 4 && !weapon;
            let alpha = if costume || group == 3 { draw.alpha } else { None };
            let finish = if costume { draw.lighting.map(Finish::read) } else { None };
            let batch = batches.entry((draw.texture, draw.material, alpha, finish)).or_insert_with(Vec::new);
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
        for ((image, material, alpha, finish), mut indices) in batches {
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
            let surface = model::packet_surface(group, slot, image, material, alpha, pixels.as_deref());
            if surface == model::Surface::Omit {
                continue;
            }
            // Preserve the secondary intensity channel on solid materials.
            // It controls the specular response independently of coverage.
            // Gloss on the castle's metal fittings and the temple's blue
            // inlays is a secondary lighting pass. Foliage also uses this
            // blend equation, so do not force all such draws opaque.
            let detail = group == 3 && alpha == Some(model::AlphaUse::Gloss) && material == 3 && super::scenery::architecture(slot, image);
            let solid = surface == model::Surface::Opaque || detail;
            let layer = if group == 3 { super::scenery::layer(slot, image, material) } else { None };
            let response = match (group, weapon, solid) {
                // Only the two polished tile sheets in the shrine. The
                // grout, steps and blue inlays retain their own finish.
                (3, _, _) if slot == 20 && matches!(image, Some(30 | 32)) => [0., 1., 1., 0.33],
                (3, _, true) => [0.32, 28., 1., 0.],
                (3, _, false) => [0., 1., 0., 0.],
                (_, true, _) => [0.72, 56., if solid { 1. } else { 0. }, 0.],
                _ => finish.map_or(if solid { [0.13, 30., 1., 0.] } else { [0.055, 24., 0., 0.] }, |f| f.response(solid)),
            };
            let fog = group == 3 && !super::scenery::backdrop(slot, image);
            for v in &mut vertices {
                if fog {
                    v.normal[3] = 16.;
                }
                v.cell = layer.map_or(response, |(_, cell)| cell);
            }
            if group == 3 && !background && layer.is_none() {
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
            let mesh = if group == 3 {
                r.static_mesh(&vertices, &indices, tex).lit_surface(layer.map_or(Surface::Scenery, |(kind, _)| kind))
            } else {
                r.dynamic_mesh(&vertices, &indices, tex).lit_surface(Surface::Actor)
            };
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
// The short pleated skirts are authored flat in the horizontal plane.
// Rotate the original chains from the hips towards gravity. Let each panel
// flare over the nearer thigh, including a lifted knee during a kick.
struct Skirt(Vec<(usize, Vec<usize>)>);
impl Skirt {
    fn new(model: &Model) -> Self {
        let mut panels = Vec::new();
        for (i, joint) in model.joints.iter().enumerate() {
            if joint.parent != Some(12) || !joint.name.starts_with("SK") || !joint.name.ends_with("__swing") || !joint.name.as_bytes().get(2).is_some_and(u8::is_ascii_digit) {
                continue;
            }
            let mut chain = vec![i];
            for (child, joint) in model.joints.iter().enumerate().skip(i + 1) {
                if joint.parent.is_some_and(|j| chain.contains(&j)) {
                    chain.push(child);
                }
            }
            panels.push((i, chain));
        }
        Self(panels)
    }
    fn pose(&self, bones: &mut [Mat4]) {
        if self.0.is_empty() || bones.len() <= 18 {
            return;
        }
        let hip = bones[12].w_axis.truncate();
        let down = (Vec3::NEG_Y + bones[12].x_axis.truncate() * 0.4).normalize_or_zero();
        for (root, chain) in &self.0 {
            let pivot = bones[*root].w_axis.truncate();
            let relative = pivot - hip;
            let radial = (relative - down * relative.dot(down)).normalize_or_zero();
            let axis = bones[*root].x_axis.truncate().normalize_or_zero();
            if axis.dot(radial) < 0.45 {
                continue;
            }
            let mut open = 0.32f32;
            for thigh in [13, 17] {
                let knee = bones[thigh + 1].w_axis.truncate();
                let leg = knee - bones[thigh].w_axis.truncate();
                let near = (knee - hip).normalize_or_zero().dot(radial).max(0.);
                let angle = leg.dot(radial).atan2(leg.dot(down).max(0.));
                open = open.max(0.32 + near * angle.clamp(0., 1.35));
            }
            let (sin, cos) = open.sin_cos();
            let q = Quat::from_rotation_arc(axis, (radial * sin + down * cos).normalize_or_zero());
            let transform = Mat4::from_rotation_translation(q, pivot - q * pivot);
            for &index in chain {
                bones[index] = transform * bones[index];
            }
        }
    }
}

enum Source<'a> {
    Local(&'a Fight, Option<Cut>),
    Guest(u32, Option<&'a [Mat4]>),
}
pub(in crate::games) struct Player {
    guest_voices: Option<super::voices::Bank>,
    speech: f32,
    correctives: super::correctives::Correctives,
    hair: Hair,
    cloth: super::cloth::Cloth,
    skirt: Skirt,
    feet: Feet,
    hands: Option<Hands>,
    body: Object,
    weapon: Option<Object>,
    weapon_style: Option<usize>,
    root: std::path::PathBuf,
}
impl Player {
    pub(in crate::games) fn load(r: &Renderer, root: &Path, actor: &Actor, outfit: usize) -> Result<Self> {
        let slot = fighter_slot(actor.slot) + outfit;
        let bytes = record(root, 4, slot)?;
        let parts = sections(&bytes);
        let body = Object::read(r, &parts, 4, slot, false, false)?;
        Ok(Self {
            guest_voices: None,
            speech: 0.,
            hands: Hands::load(root).map_err(|e| log::warn!("Soulcalibur II hands: {e:#}")).ok(),
            correctives: super::correctives::Correctives::new(&body.model.joints, parts[0]),
            hair: Hair::new(&body.model),
            cloth: super::cloth::Cloth::new(&body.model.joints, parts[0]),
            skirt: Skirt::new(&body.model),
            feet: Feet::new(&body.model),
            body,
            weapon: None,
            weapon_style: None,
            root: root.to_owned(),
        })
    }
    pub(in crate::games) fn load_guest(r: &Renderer, root: &Path, actor: &Actor, outfit: usize) -> Result<Self> {
        let mut player = Self::load(r, root, actor, outfit)?;
        player.guest_voices = Some(super::voices::Bank::read(root, actor.slot));
        Ok(player)
    }
    pub(in crate::games) fn guest_voice(&self, guest: &kumite_game::soulcalibur2::guest::Guest, phase: kumite_game::crossover::Phase) -> Option<std::sync::Arc<[f32]>> {
        self.guest_voices.as_ref()?.guest(guest, phase)
    }
    pub(in crate::games) fn prepare_guest(&mut self, r: &Renderer, guest: &kumite_game::soulcalibur2::guest::Guest, paired: Option<&[Mat4]>) -> Result<()> {
        self.pose(r, &guest.actor, &[], Source::Guest(guest.tick, paired))?;
        Ok(())
    }
    pub(in crate::games) fn meshes<'a>(&'a self, out: &mut Vec<&'a StaticMesh>) {
        self.body.meshes(out);
        if let Some(w) = &self.weapon {
            w.meshes(out);
        }
    }
    fn pose(&mut self, r: &Renderer, actor: &Actor, floor: &[Patch], src: Source<'_>) -> Result<Framing> {
        let (local, cut, clock, paired) = match src {
            Source::Local(f, c) => (Some(f), c, (f.round, f.time + f.finished), None),
            Source::Guest(t, p) => (None, None, (0, t as usize), p),
        };
        let style = actor.style.owner;
        let weapon_slot = fighter_slot(style) + 16 + actor.style.weapon;
        if self.weapon_style != Some(weapon_slot) {
            self.weapon = if style == 23 { None } else { Some(Object::actor(r, &self.root, weapon_slot, true)?) };
            self.weapon_style = Some(weapon_slot);
        }
        let mut world = actor.world();
        let mut ground = actor.position + Vec3::Y * actor.elevation;
        let (frame, stamp) = if let (Some(fight), Some(take)) = (local, cut)
            && let Some((seat, clip)) = take.clip(fight)
        {
            let frame = clip.sample(take.tick);
            let offset = frame.pose.root - clip.sample(0).pose.root;
            let shift = world.transform_vector3(Vec3::new(offset.x, 0., offset.z));
            let moved = fight.presentation_ground(actor, shift);
            world.w_axis += (moved - ground).extend(0.);
            ground = moved;
            (frame, (240 + seat as u8, take.tick))
        } else {
            (actor.pose(), clock)
        };
        let mut matrices = frame.matrices(&self.body.model, world)?;
        if let Some(adjusted) = paired.filter(|p| p.len() >= 21) {
            let original = matrices.clone();
            matrices[..21].copy_from_slice(&adjusted[..21]);
            for i in 21..matrices.len() {
                if let Some(j) = self.body.model.joints[i].parent {
                    matrices[i] = matrices[j] * original[j].inverse() * original[i];
                }
            }
        }
        let forward = world.z_axis.truncate();
        let resting = cut.is_none() && matches!(actor.action, Action::Idle | Action::Guard | Action::Crouch);
        let lift = if paired.is_some() || actor.airborne() || actor.downed() || actor.fall_distance > 0. {
            0.
        } else {
            self.feet.plant(&self.body.model, &mut matrices, ground.y, forward, resting, |p| {
                let y = local.map_or(Some(ground.y), |f| f.floor_height(p))?;
                Some(light::surface(floor, Vec3::new(p.x, y, p.z)).map_or(y, |(height, _)| height))
            })
        };
        world.w_axis.y += lift;
        let performance = cut.zip(local).and_then(|(c, f)| c.clip(f)).map(|(_, anim)| anim);
        if let Some(clip) = performance {
            clip.place_wrists(stamp.1, &self.body.model.joints, &mut matrices);
        }
        if let Some(hands) = &self.hands {
            hands.pose(&self.body.model.joints, &mut matrices, style, &frame, stamp.1, performance);
        }
        let pain = if cut.is_none() && actor.action == Action::Hurt { 1. - (actor.frame as f32 / 15.).min(1.) } else { 0. };
        let tick = cut.map_or(clock.1, |c| c.tick);
        super::expression::apply(&self.body.model.joints, &mut matrices, tick + actor.slot * 47, if cut.is_some() { self.speech } else { 0. }, pain);
        self.correctives.pose(&mut matrices);
        self.skirt.pose(&mut matrices);
        ground.y = light::surface(floor, ground).map_or(ground.y, |(y, _)| y);
        self.hair.pose(&mut matrices, stamp, ground.y);
        self.cloth.pose(&mut matrices, stamp, ground.y);
        let exposure = light::exposure(floor, ground);
        self.body.place(r, &matrices, exposure)?;
        if let Some(weapon) = &mut self.weapon {
            let mut transforms = frame.weapon_matrices(&actor.style, &weapon.model, world, &matrices)?;
            if transforms.is_empty() {
                transforms.push(world)
            }
            weapon.place(r, &transforms, exposure)?;
        }
        Ok(Framing::new(&matrices, ground))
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
    pub(in crate::games) fn meshes(&self) -> Vec<&StaticMesh> {
        let mut out = Vec::new();
        self.stage.meshes(&mut out);
        out
    }
    pub(in crate::games) fn lighting(&self, camera: &mut Camera, tick: usize) {
        camera.surface_tick = tick as u32;
        let mut light = self.light.stage_light();
        if self.polished {
            let pulse = super::scenery::flame_light(self.id, tick);
            light.fill += Vec3::new(1., 0.6, 0.2) * pulse;
            light.fill = light.fill.max(Vec3::ZERO);
        }
        camera.light = Some(light);
        camera.reflection = (self.polished && self.id == 20).then_some(SHRINE_REFLECTION_PLANE);
        if let Some((colour, near, far)) = self.light.haze {
            let slope = 255. / (far - near);
            camera.background = Some(colour.to_array().map(|c| (c * 255.).round() as u8));
            camera.fog = Some((colour.to_array(), [255. + near * slope, -0.001 * slope, 0.]));
        }
    }
    pub fn draw(&self, r: &mut Renderer, tick: usize, layer: &mut dyn Overlay) -> Result<()> {
        let (sin, cos) = (tick as f32 * 0.003).sin_cos();
        let mut camera = Camera::new(Vec3::new(4.3 * sin, 2.1, 4.3 * cos), Vec3::Y * 0.85, 0.86);
        camera.gamma = true;
        self.lighting(&mut camera, tick);
        camera.clip = Some((0.1, 10000.));
        let mut meshes = vec![];
        self.stage.meshes(&mut meshes);
        r.render_with(&camera, &[], &meshes, &[], None, &[], Some(layer))?;
        Ok(())
    }
}
pub(super) struct Scene {
    arena: Preview,
    players: [Player; 2],
    pub effects: Effects,
    shot: Option<Shot>,
    disappeared: [bool; 2],
    weapon_only: bool,
}
impl Scene {
    pub fn load(root: &Path, r: &Renderer, stage: Preview, fight: &Fight, outfits: [usize; 2]) -> Result<Self> {
        Ok(Self {
            arena: stage,
            disappeared: [false; 2],
            weapon_only: false,
            shot: None,
            effects: Effects::load(root, r)?,
            players: [Player::load(r, root, &fight.actors[0], outfits[0])?, Player::load(r, root, &fight.actors[1], outfits[1])?],
        })
    }
    fn performance(&mut self, r: &Renderer, fight: &Fight, cut: Cut) -> Result<Camera> {
        self.effects.begin();
        let t = cut.tick as f32 / cut.duration(fight) as f32;
        let eased = t * t * (3. - 2. * t);
        let mut camera = if let Some((i, _)) = cut.clip(fight) {
            let actor = &fight.actors[i];
            let body = self.players[i].pose(r, actor, &self.arena.stage.floor, Source::Local(fight, Some(cut)))?;
            let ground = body.ground;
            let (turn, pitch) = cut.angles(fight, eased);
            let (eye, target, distance) = body.camera(turn, pitch, eased, r.aspect(), matches!(cut.shot, Shot::Entrance(_)));
            let mut cam = Camera::new(eye, target, 0.63);
            cam.clip = Some(((distance - 2.15).max(0.1), 10000.));
            let slope = self.arena.light.slope();
            cam.shadow = Some(Shadow { toward: Vec3::new(slope.x, 1., slope.y), floor: ground.y, colour: Vec3::ZERO, alpha: Some(0.54), around: Some([ground, body.head]) });
            cam
        } else {
            let yaw = -0.98 + eased * 1.15;
            let radius = 6.6 - eased * 2.2;
            let floor = fight.floor_height(Vec3::ZERO).unwrap_or(0.);
            let goal = Vec3::Y * (floor + 0.77);
            let eye = goal + Vec3::new(yaw.sin() * radius, 2.7 - eased * 1.87, yaw.cos() * radius);
            let mut cam = Camera::new(eye, goal, 0.87);
            cam.clip = Some(((radius - 4.0).max(0.1), 10000.));
            cam
        };
        camera.gamma = true;
        self.arena.lighting(&mut camera, cut.tick);
        Ok(camera)
    }
    pub fn prepare(&mut self, r: &Renderer, fight: &Fight, cut: Option<Cut>, replay: Option<f32>, speech: f32) -> Result<Camera> {
        self.shot = cut.map(|c| c.shot);
        self.weapon_only = cut.is_none() && fight.mission.as_ref().is_some_and(|m| m.hide_body());
        self.disappeared = fight.actors.each_ref().map(|a| cut.is_none() && a.fall_distance > 4.5);
        if let Some(take) = cut {
            if let Some((seat, _)) = take.clip(fight) {
                self.players[seat].speech = speech;
            }
            return self.performance(r, fight, take);
        }
        let [a, b] = fight.actors.each_ref().map(|p| p.position + Vec3::Y * p.elevation);
        let shrine = self.arena.id == 20;
        let mut target = (a + b) * 0.5 + Vec3::Y * if shrine { 1.0 } else { 1.08 };
        let separation = a.distance(b);
        let distance = (3.82 + 0.78 * (separation - 1.6).max(0.)).max((separation + 2.5) / (r.aspect() * 0.72));
        // During a throw the two roots can cross or coincide. Keep the
        // original viewing side and frame the airborne and grounded bodies.
        let mut side = (b - a).cross(Vec3::Y).try_normalize().unwrap_or(Vec3::Z);
        if side.z < 0. {
            side = -side;
        }
        let phase = fight.throw_phase();
        let arc = phase.map_or(0., |t| (t * std::f32::consts::PI).sin().powi(2));
        if phase.is_some() {
            let yaw = fight.actors[0].yaw;
            side = Vec3::new(-yaw.cos(), 0., yaw.sin());
            if side.z < 0. {
                side = -side;
            }
        }
        // Reuse the two rendered poses. Some reaction clips contain their
        // own vertical travel without a simulated launch (e.g. row 346).
        let mut pose = |i: usize| self.players[i].pose(r, &fight.actors[i], &self.arena.stage.floor, Source::Local(fight, None));
        let bodies = [pose(0)?, pose(1)?];
        let (focus, half_height) = Framing::fight_height(&bodies, target.y);
        target.y = focus;
        // Use a longer lens in the shrine. Preserve the vertical extent as
        // the camera backs away, and keep foreground walls out of the shot.
        let (distance, elevation, fov) = if shrine { (distance * 1.52, 0.50, 0.435) } else { (distance, 0.75, 0.66) };
        let distance = distance.max(half_height / (0.5_f32 * fov).tan() + 0.42);
        let angle = replay.map_or(0., |t| (t - 0.5) * 0.76);
        let side = Quat::from_rotation_y(0.48 * arc + angle) * side;
        let eye = target + side * distance + Vec3::Y * (elevation + arc * 0.85);
        let mut cam = Camera::new(eye, target, fov);
        cam.gamma = true;
        // Allow space in front of both fighters, including a long weapon
        // and the near end of the action when the replay camera turns.
        let depth = side.dot(b - a).abs() * 0.5;
        cam.clip = Some(((distance - depth - 2.25).max(0.1), 10000.));
        self.arena.lighting(&mut cam, fight.time + fight.finished);
        let slope = self.arena.light.slope();
        let [ga, gb] = [a, b].map(|p| light::surface(&self.arena.stage.floor, p).map_or(p.y, |(y, _)| y));
        cam.shadow = Some(Shadow { toward: Vec3::new(slope.x, 1., slope.y), floor: ga.min(gb), colour: Vec3::ZERO, alpha: Some(0.54), around: Some([a, b]) });
        self.effects.begin();
        for (i, p) in self.players.iter().enumerate() {
            let actor = &fight.actors[i];
            if actor.action == Action::Down && actor.fall_distance == 0. && actor.frame < 16 {
                self.effects.dust(actor.position.with_y([ga, gb][i]), actor.frame, &cam);
            }
            if let Some(hit) = &fight.impacts[i] {
                self.effects.contact(i, hit, &p.body.model, &mut cam, r.aspect())?;
            }
            if fight.finished < 5
                && let Action::Strike(id) = actor.action
                && actor.style.strikes[id].mask & 0x00f0_0000 != 0
            {
                self.effects.trail(actor, fight.finished);
            }
        }
        Ok(cam)
    }
    pub fn draw(&self, r: &mut Renderer, cam: &Camera, layer: &mut dyn Overlay) -> Result<()> {
        let mut meshes = Vec::new();
        self.arena.stage.meshes(&mut meshes);
        for (i, p) in self.players.iter().enumerate() {
            match self.shot {
                Some(Shot::Arena) => break,
                Some(Shot::Entrance(n) | Shot::Victory(n)) if i != n => continue,
                _ => {}
            }
            if self.disappeared[i] {
                continue;
            }
            if !self.weapon_only || i == 0 || p.weapon.is_none() {
                p.body.meshes(&mut meshes);
            }
            if let Some(w) = &p.weapon {
                w.meshes(&mut meshes);
            }
        }
        r.render_with(cam, &[], &meshes, &[], self.effects.particles().as_ref(), &[], Some(layer))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_keeps_coverage_and_uses_a_softer_highlight() {
        let light = model::Lighting { ambient: Vec3::new(0.10, 0.07, 0.06), diffuse: Vec3::ONE, specular: Vec3::new(0.25, 0.19, 0.12), focus: 5.09 };
        let skin = Finish::read(light);
        let steel = Finish::read(model::Lighting { ambient: Vec3::ZERO, specular: Vec3::splat(0.8), focus: 9.47, ..light });
        assert_eq!(skin.response(true)[2], 2.);
        assert_eq!(skin.response(false)[2], 0.);
        assert_eq!(steel.response(true)[2], 1.);
        assert!(skin.strength < steel.strength && skin.focus < steel.focus);
    }

    #[test]
    fn short_skirt_stays_attached_and_moves_with_the_knee() {
        let joint = model::Joint { name: String::new(), parent: None, translation: Vec3::ZERO, rotation: Vec3::ZERO };
        let mut model = Model { joints: vec![joint; 24], ..Default::default() };
        model.joints[21].parent = Some(12);
        model.joints[21].name = "SK1L1__swing".into();
        model.joints[22].parent = Some(21);
        model.joints[23].parent = Some(12);
        model.joints[23].name = "belt1__swing".into();
        let skirt = Skirt::new(&model);
        let mut pose = [Mat4::IDENTITY; 24];
        pose[12] = Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_2);
        pose[14] = Mat4::from_translation(-Vec3::Y * 0.4);
        pose[18] = pose[14];
        pose[21] = Mat4::from_translation(Vec3::X * 0.11);
        pose[22] = Mat4::from_translation(Vec3::X * 0.41);
        let mut raised = pose;
        raised[14] = Mat4::from_translation(Vec3::X * 0.4);
        skirt.pose(&mut pose);
        skirt.pose(&mut raised);
        assert!(pose[22].w_axis.y < -0.25 && raised[22].w_axis.y > -0.05);
        for bones in [pose, raised] {
            assert!((bones[21].w_axis.x - 0.11).abs() < 1e-5);
            assert!((bones[22].w_axis.distance(bones[21].w_axis) - 0.30).abs() < 1e-5);
            assert_eq!(bones[23], Mat4::IDENTITY);
        }
    }

    // A vertex shared by two bones must reconstruct the same point from
    // either weighted local position in the neutral pose. The standard US
    // face palette spans the brows through the tongue. Exclude rigid masks.
    #[test]
    #[ignore = "needs an exported US disc in OK_SC2"]
    fn face_influences_agree_in_every_costume() -> Result<()> {
        use ok_soulcalibur2_converter::FIGHTER_IDS;
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").expect("set OK_SC2"));
        let mut checked = 0;
        for i in 0..FIGHTER_IDS.len() {
            for n in 0..8 {
                let slot = fighter_slot(i) + n;
                if !root.join(format!("olk/4-{slot}.bin")).is_file() {
                    continue;
                }
                let bytes = record(&root, 4, slot)?;
                let data = sections(&bytes)[0];
                let model = model::read(data, &texture::textures(data)?)?;
                if model.joints.get(79).is_none_or(|j| j.name != "AGO") {
                    continue;
                }
                let world = model::world(&model.joints)?;
                let mut count = 0;
                let mut sum = 0.;
                for vertex in &model.vertices {
                    let weights = &model.weights[vertex.weights.clone()];
                    if !weights.iter().any(|w| (60..=85).contains(&w.joint)) {
                        continue;
                    }
                    let point = |w: &model::Influence| (world[w.joint as usize] * w.position).truncate() / w.position.w;
                    for pair in weights.windows(2) {
                        if pair[0].position.w.min(pair[1].position.w) < 0.01 {
                            continue;
                        }
                        sum += point(&pair[0]).distance(point(&pair[1]));
                        count += 1;
                    }
                }
                if count > 0 {
                    assert!(sum / (count as f32) < 0.00001, "face bind mismatch in slot {slot}");
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 50);
        Ok(())
    }
}
