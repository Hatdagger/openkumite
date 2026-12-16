//! Native match view. Stage coordinates are one quarter of motion units.
use super::raster::{Frame, Page, Pixel, Vertex, H, W};
use anyhow::{ensure, Context, Result};
use glam::{Mat3, Vec2, Vec3};
use kumite_game::tobal2::fight::{Fight, Fighter, Pick, DEFAULT_MATCH};
use kumite_game::tobal2::rig;
use ok_tobal2_converter::{
    blocks::parts,
    geometry::{Dimensions, Geometry},
    texture,
    vram::Vram,
};
use std::path::Path;

#[path = "gpu.rs"]
pub(crate) mod gpu;
#[path = "rooms.rs"]
mod rooms;
fn vector(p: [i32; 3]) -> Vec3 {
    Vec3::from_array(p.map(|x| x as f32))
}
// Arena block zero contains three directional lights and an ambient
// term. Directions and RGB weights are separate padded triplets.
struct Lights {
    directions: Mat3,
    colors: Mat3,
    ambient: Vec3,
}
impl Lights {
    fn read(data: &[u8]) -> Result<Self> {
        ensure!(data.len() >= 168, "Incomplete Tobal 2 arena lights");
        let at = |byte: usize| {
            let mut a = [0; 3];
            for (value, raw) in a.iter_mut().zip(data[byte..byte + 12].as_chunks::<4>().0) {
                *value = i32::from_le_bytes(*raw);
            }
            vector(a)
        };
        let directions = Mat3::from_cols_array_2d(&[60, 76, 92].map(|i| at(i).normalize_or_zero().to_array())).transpose();
        let colors = Mat3::from_cols(at(108), at(124), at(140)) / 4096.;
        Ok(Self { directions, colors, ambient: at(156) / 4096. })
    }
}
struct ActorLight<'a> {
    stage: &'a Lights,
    local: [Mat3; 65],
}
impl ActorLight<'_> {
    fn shade(&self, joint: usize, normal: Vec3) -> Vec3 {
        let intensity = (self.local[joint] * (normal / 4096.)).max(Vec3::ZERO);
        self.stage.ambient + self.stage.colors * intensity
    }
}

struct Corner {
    index: usize,
    uv: Vec2,
    normal: Option<Vec3>,
    color: Vec3,
}
struct Polygon {
    corners: Vec<Corner>,
    page: Option<Page>,
}
struct Model {
    vertices: Vec<(usize, Vec3)>,
    faces: Vec<Polygon>,
    mem: std::sync::Arc<Vram>,
    projected: Vec<Vec3>,
}
impl Model {
    fn new(g: Geometry<'_>, mem: impl Into<std::sync::Arc<Vram>>) -> Self {
        let projected = vec![Vec3::ZERO; g.vertices.len()];
        let vertices = g.vertices.iter().map(|v| (v.bone, vector(v.position))).collect();
        let faces = g
            .faces
            .iter()
            .map(|f| {
                let data = match f.opcode {
                    28..=31 => &f.packet[8..],
                    34 | 35 => &f.packet[4..],
                    _ => &[],
                };
                let page = (!data.is_empty()).then(|| Page { page: u16::from_le_bytes([data[6], data[7]]), clut: u16::from_le_bytes([data[2], data[3]]) });
                let corners = f
                    .indices()
                    .iter()
                    .enumerate()
                    .map(|(j, &index)| {
                        let v = &g.vertices[index];
                        let p = [0, 4, 8, 10][j];
                        let uv = if page.is_some() { Vec2::new(data[p] as f32, data[p + 1] as f32) } else { Vec2::ZERO };
                        let color = f.shades[j].or(f.color).or(v.color).unwrap_or([128; 3]);
                        Corner { index, uv, color: Vec3::from_array(color.map(f32::from)), normal: f.normal.or(v.normal).map(vector) }
                    })
                    .collect();
                Polygon { corners, page }
            })
            .collect();
        Self { vertices, faces, mem: mem.into(), projected }
    }
    fn draw(&self, out: &mut Frame, light: Option<&ActorLight<'_>>, shadow: bool) {
        for face in &self.faces {
            let mut points = [Vertex::default(); 4];
            let mut visible = true;
            for (vertex, c) in points.iter_mut().zip(&face.corners) {
                vertex.pos = self.projected[c.index];
                if vertex.pos.z <= 0. {
                    visible = false;
                    break;
                }
                vertex.uv = c.uv;
                vertex.color = if shadow {
                    Vec3::ZERO
                } else if let (Some(light), Some(normal)) = (light, c.normal) {
                    c.color * light.shade(self.vertices[c.index].0, normal)
                } else {
                    c.color
                };
            }
            if !visible {
                continue;
            }
            let page = if shadow { None } else { face.page };
            let [a, b, c, d] = points;
            if face.corners.len() == 4 {
                out.triangle(&self.mem, page, [a, b, d]);
                out.triangle(&self.mem, page, [b, c, d]);
            } else {
                out.triangle(&self.mem, page, [a, b, c])
            }
        }
    }
}
struct Body {
    model: Model,
    dimensions: Dimensions,
}
impl Body {
    fn load(root: &Path, id: usize) -> Result<Self> {
        let read = |j| kumite_fs::read(&root.join(format!("parts/{id:04}_{j:03}.bin")));
        let bytes = read(0)?;
        let (dimensions, g) = Geometry::fighter(&bytes).context("Invalid Tobal 2 fighter mesh")?;
        ensure!(g.vertices.iter().all(|v| v.bone < 65), "Invalid fighter joint");
        let mut mem = Vram::default();
        let pixels = read(2)?;
        if pixels != [0; 4] {
            mem.upload(&pixels)?;
        }
        Ok(Self { model: Model::new(g, mem), dimensions })
    }
    fn draw(&mut self, out: &mut Frame, camera: &Camera, p: &Fighter, stage: &Lights) {
        self.draw_pose(out, p, stage, |point| camera.actor(point));
    }
    fn draw_pose(&mut self, out: &mut Frame, p: &Fighter, stage: &Lights, project: impl Fn(Vec3) -> Vec3) {
        let joints = rig::solve(p, &self.dimensions);
        let light = ActorLight { stage, local: joints.map(|j| stage.directions * Mat3::from(j.matrix3)) };
        for shadow in [true, false] {
            if shadow && p.state == kumite_game::tobal2::fight::State::Falling {
                continue;
            }
            for (dst, &(bone, local)) in self.model.projected.iter_mut().zip(&self.model.vertices) {
                let mut point = joints[bone].transform_point3(local);
                if shadow {
                    point.x += point.y * 0.035;
                    point.z -= point.y * 0.11;
                    point.y = 0.;
                }
                *dst = project(point);
            }
            self.model.draw(out, Some(&light), shadow);
        }
    }
}

struct Camera {
    center: Vec2,
    right: Vec2,
    distance: f32,
}
impl Camera {
    fn new(f: &Fight) -> Self {
        let [a, b] = f.players.each_ref().map(|p| p.pos);
        let right = (b - a).try_normalize().unwrap_or(Vec2::X);
        let distance = 768. + ((a - b).length() - 2048.).max(0.) * 0.38;
        // Keep unusually tall or airborne opponents inside the frame.
        let height = f.players.iter().filter(|p| p.pick.slot >= 10).map(|p| p.target(3).y.max(p.target(0).y)).fold(0., f32::max);
        Self { center: (a + b) * 0.5, right, distance: distance.max((height + 480.) * 0.39) }
    }
    fn project(&self, p: Vec3, h: f32, v: f32, height: f32) -> Vec3 {
        let delta = Vec2::new(p.x, p.z) - self.center;
        let z = self.distance - delta.dot(self.right.perp()) * h;
        let k = 512. / z.max(1.);
        Vec3::new((255.999 + k * delta.dot(self.right) * h).floor(), (240. + k * (height - p.y * v)).floor(), z)
    }
    fn actor(&self, p: Vec3) -> Vec3 {
        // At the opening shot the actor plane is 4112 motion units
        // away. Y includes the pixel aspect correction for a 4:3 display.
        let scale = 768. / 4112.;
        self.project(p, scale, scale * 1.25, 310.)
    }
}
struct Stage {
    lights: Lights,
    mesh: Model,
    sky: super::backdrop::Backdrop,
    id: usize,
}
impl Stage {
    fn load(root: &Path, id: usize) -> Result<Self> {
        let data = kumite_fs::read(&root.join(format!("raw/{id:04}.bin")))?;
        let blocks = parts(&data);
        let header = blocks.first().context("Missing arena settings")?;
        let lights = Lights::read(header)?;
        let g = Geometry::arena(&blocks).context("Invalid Tobal 2 arena")?;
        let mut mem = Vram::default();
        let maps = texture::scan(blocks.get(3).context("Missing arena textures")?).take(64).map(|(_, tex)| tex).collect::<Vec<_>>();
        for t in &maps {
            mem.tim(t)?;
        }
        let sky = super::backdrop::Backdrop::new(id, header, &maps)?;
        Ok(Self { id, lights, mesh: Model::new(g, mem), sky })
    }
    fn draw(&mut self, out: &mut Frame, cam: &Camera) {
        self.sky.draw(out, cam.right.to_angle());
        for (dst, &(_, p)) in self.mesh.projected.iter_mut().zip(&self.mesh.vertices) {
            // The spires use a longer camera distance than the ring plane.
            let spire = p.x.abs().max(p.z.abs()) > 1536.;
            let offset = if spire { 256. } else { 0. };
            let view = Camera { center: cam.center * (1536. / kumite_game::tobal2::fight::EDGE), distance: cam.distance + offset, ..*cam };
            *dst = if spire { view.project(p, 1., 1.25, 414.) } else { view.project(p, 1., 1., 310.) };
        }
        self.mesh.draw(out, None, false);
    }
}
// Cache only the two static environments. The camera, logos and portraits
// remain separate from the match render resources.
pub(super) fn menu_background(root: &Path, id: usize) -> Result<Vec<Pixel>> {
    let raw = kumite_fs::read(&root.join(format!("raw/{id:04}.bin")))?;
    let g = Geometry::arena(&parts(&raw)).context("Missing menu scenery")?;
    let mut mem = Vram::default();
    for (_, t) in texture::scan(&raw) {
        mem.tim(&t)?;
    }
    let mut out = Frame::new();
    let title = id == 635;
    let white = [128; 3];
    if title {
        out.rect([0, 0, W, H], [115, 165, 239]);
        out.rect([0, 296, W, 50], [41, 66, 16]);
        out.rect([0, 346, W, 134], [20, 20, 10]);
        for i in 1..6 {
            out.sprite(&mem, Page { page: if i < 4 { 168 + i } else { 180 + i }, clut: (480 + i) * 64 + 16 }, [i32::from(i) * 128 - 192, 136], [0, 0], [128, 160], white);
        }
    } else {
        out.rect([0, 0, W, H], [140, 140, 183]);
        out.rect([0, 324, W, 156], [24, 16, 8]);
        for (x, u, v, row) in [(128, 128, 64, 496), (0, 128, 108, 495), (384, 128, 64, 496), (256, 128, 108, 495)] {
            out.sprite(&mem, Page { page: 59, clut: row * 64 + 24 }, [x, 280], [u, v], [128, 44], white);
        }
        for (i, (page, u, v, row)) in
            [(169, 64, 0, 492), (169, 0, 0, 493), (168, 64, 0, 494), (168, 0, 0, 495), (170, 64, 120, 480), (170, 0, 120, 481), (169, 64, 120, 482), (169, 0, 120, 483)].into_iter().enumerate()
        {
            out.sprite(&mem, Page { page, clut: row * 64 + 16 }, [64 * i as i32, 160], [u, v], [64, 120], white);
        }
        for (x, u, pal) in [(256, 0, 31773), (384, 128, 31772)] {
            out.sprite(&mem, Page { page: 43, clut: pal }, [x, 96], [u, 120], [128, 64], white);
        }
    }
    let mut mesh = Model::new(g, mem);
    // The central 256-unit floor tile spans 171 pixels on the title
    // screen and 121 on selection. Each backdrop has its own camera.
    let (distance, height) = if title { (768., 311.) } else { (1088., 250.) };
    let camera = Camera { center: Vec2::ZERO, right: Vec2::X, distance };
    for (dst, &(_, p)) in mesh.projected.iter_mut().zip(&mesh.vertices) {
        *dst = camera.project(p, 1., 1.25, height);
    }
    mesh.draw(&mut out, None, false);
    out.rect([0, 0, W, 12], [0; 3]);
    out.rect([0, 470, W, 10], [0; 3]);
    Ok(out.pixels)
}

/// Static arena card. The highlighted stage has an independent live camera.
pub(crate) fn arena_card(root: &Path, id: usize) -> Result<image::RgbaImage> {
    let mut stage = Stage::load(root, id)?;
    let mut out = Frame::new();
    stage.draw(&mut out, &Camera { center: Vec2::ZERO, right: Vec2::X, distance: 1072. });
    let pic = image::RgbaImage::from_raw(W as u32, H as u32, out.pixels.into_flattened()).context("stage card dimensions")?;
    Ok(image::imageops::resize(&pic, 256, 192, image::imageops::FilterType::Triangle))
}

/// Cacheable picker portrait from the selected model. Bosses and Quest
/// creatures have no starter portrait on the disc.
pub(crate) fn portrait(root: &Path, slot: usize, alternate: bool) -> Result<image::RgbaImage> {
    let [mut actor, _] = Fight::matchup(root, [Pick { slot, alternate }, Pick::first(0)])?.players;
    let mut body = Body::load(root, actor.model)?;
    actor.pos = Vec2::ZERO;
    actor.face = Vec2::new(0.56, 0.83).normalize();
    let mut out = Frame::new();
    out.pixels.fill([0; 4]);
    let lights = Lights { directions: Mat3::from_cols(Vec3::X, Vec3::Y, Vec3::Z), colors: Mat3::from_cols(Vec3::splat(0.11), Vec3::splat(0.55), Vec3::splat(0.44)), ambient: Vec3::splat(0.63) };
    let head = actor.target(3);
    let scale = if slot < 10 { 780. } else { 330. } / head.y.max(700.);
    body.draw_pose(&mut out, &actor, &lights, |p| Vec3::new(256. + (p.x - head.x) * scale, 148. - (p.y - head.y) * scale, 8000. - p.z));
    let pic = image::RgbaImage::from_raw(W as u32, H as u32, out.pixels.into_flattened()).context("portrait dimensions")?;
    Ok(image::imageops::resize(&pic, 256, 240, image::imageops::FilterType::Triangle))
}

pub(super) struct MatchScene {
    room: Option<rooms::Room>,
    frame: Frame,
    stage: Stage,
    hud: Vram,
    party: Vec<(usize, Body)>,
    bodies: [Body; 2],
    picks: [Pick; 2],
}
impl MatchScene {
    pub fn load(root: &Path) -> Result<Self> {
        let mut hud = Vram::default();
        for id in [1089, 1093, 1100] {
            let bytes = kumite_fs::read(&root.join(format!("raw/{id}.bin"))).context("Reconvert Tobal 2 for the match graphics")?;
            hud.hud(id, &bytes)?;
        }
        Ok(Self {
            room: None,
            frame: Frame::new(),
            stage: Stage::load(root, 632)?,
            hud,
            picks: DEFAULT_MATCH,
            party: Vec::new(),
            bodies: [Body::load(root, kumite_game::tobal2::fight::STARTERS[0].models[0])?, Body::load(root, kumite_game::tobal2::fight::STARTERS[1].models[0])?],
        })
    }
    pub fn menu(&mut self, art: &super::art::Art, menu: &super::menu::Menu, fight: &Fight, tick: u32) -> &[Pixel] {
        if menu.screen == super::menu::Screen::Explore {
            self.exploration(menu, fight, tick);
            return &self.frame.pixels;
        }
        art.draw(&mut self.frame, &self.hud, menu, tick);
        if menu.screen == super::menu::Screen::Select {
            let camera = Camera { center: Vec2::ZERO, right: Vec2::X, distance: 925. };
            self.frame.clear_depth();
            for (i, body) in self.bodies.iter_mut().enumerate() {
                if menu.locked[i] {
                    body.draw(&mut self.frame, &camera, &fight.players[i], &self.stage.lights);
                }
            }
        }
        &self.frame.pixels
    }
    pub fn environment(&mut self, root: &Path, id: usize) -> Result<()> {
        let id = if kumite_fs::exists(&root.join(format!("raw/{id:04}.bin"))) { id } else { 632 };
        if self.stage.id != id {
            self.stage = Stage::load(root, id)?;
        }
        Ok(())
    }
    pub fn select(&mut self, root: &Path, fight: &Fight) -> Result<()> {
        let picks = fight.players.each_ref().map(|p| p.pick);
        for (i, pick) in picks.into_iter().enumerate() {
            if self.picks[i] != pick {
                self.bodies[i] = Body::load(root, fight.players[i].model)?;
                self.picks[i] = pick;
            }
        }
        Ok(())
    }
    pub fn render(&mut self, f: &Fight, ready: bool) -> &[Pixel] {
        let out = &mut self.frame;
        let cam = Camera::new(f);
        out.clear_depth();
        self.stage.draw(out, &cam);
        self.actors(f, ready, cam)
    }
    fn actors(&mut self, f: &Fight, ready: bool, cam: Camera) -> &[Pixel] {
        let out = &mut self.frame;
        out.clear_depth();
        for (body, p) in self.bodies.iter_mut().zip(&f.players) {
            body.draw(out, &cam, p, &self.stage.lights);
        }
        for spell in f.projectiles.iter().flatten() {
            let pos = cam.actor(spell.pos);
            out.spark(&self.hud, [pos.x as i32 - 22, pos.y as i32 - 22], 44, if spell.stone { [210, 80, 255] } else { [95, 160, 255] });
        }
        if let Some((point, blocked, life)) = f.flash {
            let pos = cam.actor(point);
            super::hud::impact(out, &self.hud, pos.x as i32, pos.y as i32, blocked, life);
        }
        if !f.training {
            super::hud::draw(out, &self.hud, f, ready);
        }
        for y in [0, 470] {
            out.rect([0, y, W, if y == 0 { 12 } else { 10 }], [0; 3])
        }
        &out.pixels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn each_demo_stage_has_its_own_backdrop() -> Result<()> {
        let path = std::env::var_os("OK_TOBAL2_EXPORT").context("set OK_TOBAL2_EXPORT")?;
        let root = Path::new(&path);
        let mut scene = MatchScene::load(root)?;
        let fight = Fight::load(root)?;
        let mut frames = std::collections::HashSet::new();
        for id in kumite_game::tobal2::quest::STAGES {
            scene.environment(root, id)?;
            let pixels = scene.render(&fight, true);
            assert!(frames.insert(pixels[..W * 150].to_vec()), "repeated sky on stage {id}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn quest_status_draws_each_starter_and_keeps_time_without_spending_food() -> Result<()> {
        use super::super::{
            art::Art,
            menu::{
                adventure::{Adventure, Panel},
                Menu,
            },
        };
        use crate::menu::Key;
        use kumite_game::tobal2::fight::{catalog, STARTERS};
        let path = std::env::var_os("OK_TOBAL2_EXPORT").context("set OK_TOBAL2_EXPORT")?;
        let root = Path::new(&path);
        let art = Art::load(root)?;
        let mut scene = MatchScene::load(root)?;
        let mut portraits = std::collections::HashSet::new();
        for slot in 0..STARTERS.len() {
            let mut m = Menu::new(false);
            m.roster = catalog(root)?;
            m.adventure = Adventure::open(root);
            for key in [Key::Down, Key::Down, Key::Start, Key::Start] {
                m.input(0, key);
            }
            for _ in 0..slot {
                m.input(0, Key::Right);
            }
            for key in [Key::Start, Key::Back, Key::Start] {
                m.input(0, key);
            }
            assert_eq!(m.picks[0].slot, slot);
            assert_eq!(m.adventure.panel, Panel::Status);
            for _ in 0..360 {
                m.field_tick(Default::default());
            }
            let pack = &m.progress.quest.as_ref().unwrap().pack;
            assert_eq!((pack.elapsed_seconds(), pack.time, pack.food), (6, 0, 100));
            let f = Fight::matchup(root, m.picks)?;
            scene.select(root, &f)?;
            scene.field(root, &m)?;
            let pixels = scene.menu(&art, &m, &f, 360);
            let portrait: Vec<_> = (362..448).flat_map(|y| &pixels[y * W + 132..y * W + 201]).copied().collect();
            assert!(portrait.iter().filter(|px| px[0] > 40).count() > 10, "missing figure for starter {slot}");
            assert!(portraits.insert(portrait), "repeated figure for starter {slot}");
        }
        Ok(())
    }

    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn menu_pages_and_all_twenty_battle_models() -> Result<()> {
        use super::super::{
            art::Art,
            menu::{Action, Menu},
        };
        use crate::menu::Key;
        use kumite_game::tobal2::fight::STARTERS;
        let path = std::env::var_os("OK_TOBAL2_EXPORT").context("set OK_TOBAL2_EXPORT")?;
        let root = Path::new(&path);
        let art = Art::load(root)?;
        let mut scene = MatchScene::load(root)?;
        let f = Fight::load(root)?;
        let mut menu = Menu::new(false);
        let title = scene.menu(&art, &menu, &f, 0).to_vec();
        // Portraits and the right half of the logo occupy overlapping VRAM.
        // A return to the title must still show the red edge of the 2.
        let red = title[50 * W..260 * W].as_chunks::<W>().0.iter().flat_map(|row| &row[280..420]).filter(|p| p[0] > 100 && p[1] < 30 && p[2] < 30).count();
        assert!(red > 1000);
        menu.input(0, Key::Down);
        menu.input(0, Key::Start);
        let vs = scene.menu(&art, &menu, &f, 0).to_vec();
        for x in [50, 360] {
            assert!(vs[395 * W + x][1] > 180);
        }
        assert_eq!(menu.input(0, Key::Start), Action::Preview);
        let preview = scene.menu(&art, &menu, &f, 0);
        for y in 100..170 {
            assert_eq!(&vs[y * W + 256..(y + 1) * W], &preview[y * W + 256..(y + 1) * W]);
        }
        assert_ne!(vs, preview);
        menu.input(0, Key::Back);
        menu.input(0, Key::Back);
        assert_eq!(menu.screen, super::super::menu::Screen::Title);
        assert!(title[..296 * W] == scene.menu(&art, &menu, &f, 0)[..296 * W]);
        for slot in 0..STARTERS.len() {
            let picks = [Pick::first(slot), Pick { slot, alternate: true }];
            let fight = Fight::matchup(root, picks)?;
            scene.select(root, &fight)?;
            let frame = scene.render(&fight, true).to_vec();
            let reverse = [picks[1], picks[0]];
            let swapped = Fight::matchup(root, reverse)?;
            scene.select(root, &swapped)?;
            let other = scene.render(&swapped, true);
            for x in [32, 288] {
                assert!((110..440).any(|y| frame[y * W + x..y * W + x + 192] != other[y * W + x..y * W + x + 192]), "slot {slot}");
            }
        }
        Ok(())
    }

    #[test]
    fn opening_projection_and_tracking_share_a_frame_of_reference() {
        let camera = Camera { center: Vec2::ZERO, right: Vec2::X, distance: 768. };
        assert_eq!(camera.actor(Vec3::ZERO).truncate(), Vec2::new(255., 446.));
        let left = camera.actor(Vec3::NEG_X * 1024.);
        let right = camera.actor(Vec3::X * 1024.);
        assert_eq!(left.x, 128.);
        assert_eq!(right.x, 383.);
        let moved = Camera { center: Vec2::new(342., -701.), right: Vec2::Y, ..camera };
        assert_eq!(moved.actor(Vec3::new(342., 0., -701. - 1024.)), left);
    }

    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn disc_match_draws_both_bars_and_changes_on_contact() -> Result<()> {
        let path = std::env::var_os("OK_TOBAL2_EXPORT").context("set OK_TOBAL2_EXPORT")?;
        let root = Path::new(&path);
        let mut f = Fight::load(root)?;
        let mut scene = MatchScene::load(root)?;
        let initial = scene.render(&f, true).to_vec();
        assert_eq!(initial.len(), W * H);
        assert!(initial[..12 * W].iter().all(|p| *p == [0, 0, 0, 255]));
        for x in [26, 215, 296, 485] {
            assert!(initial[59 * W + x][1] > 200);
        }
        assert_ne!(&scene.render(&f, false)[216 * W..256 * W], &initial[216 * W..256 * W]);
        assert_eq!(scene.render(&f, true), initial);
        for _ in 0..240 {
            f.step([f.cpu(0), f.cpu(1)]);
            if f.flash.is_some() {
                break;
            }
        }
        assert!(f.flash.is_some());
        assert_ne!(&scene.render(&f, true)[160 * W..400 * W], &initial[160 * W..400 * W]);
        Ok(())
    }
}
