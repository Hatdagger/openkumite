//! Native Quest tile rendering in local motion coordinates.
use super::*;
use ok_tobal2_converter::quest::{self, Scene, TILE};
use std::sync::Arc;

pub(super) struct Room {
    id: (usize, usize),
    tiles: Vec<(usize, Vec2)>,
    meshes: Vec<Model>,
}
impl Room {
    pub(super) fn load(root: &Path, id: usize, floor: usize) -> Result<Self> {
        let [texture, geometry, map] = quest::records(id).context("Unknown Quest room")?;
        let read = |n| kumite_fs::read(&root.join(format!("raw/{n:04}.bin")));
        let b = read(texture)?;
        let mut mem = Vram::default();
        let pixels = *parts(&b).get(3).context("Missing Quest textures")?;
        if pixels.get(..4) != Some(&[0; 4]) {
            mem.upload(pixels)?;
        }
        let mem = Arc::new(mem);
        let bytes = read(geometry)?;
        let meshes = quest::tile_meshes(&bytes, 0)?.into_iter().map(|g| Model::new(g, mem.clone())).collect::<Vec<_>>();
        let bytes = read(map)?;
        let scene = Scene::read(&bytes)?;
        let layout = scene.floors.get(floor).context("Missing Quest floor")?;
        let mut tiles = Vec::new();
        for (x, y, k, _) in layout.tiles() {
            let i = scene.resolve(k).filter(|&i| i < meshes.len()).context("Missing Quest tile")?;
            tiles.push((i, Vec2::new(x as f32, y as f32) * TILE as f32));
        }
        Ok(Self { id: (id, floor), tiles, meshes })
    }
    pub(super) fn draw(&mut self, out: &mut Frame, cam: &View) {
        out.rect([0, 0, W, H], [0, 0, 0]);
        out.clear_depth();
        for &(id, base) in &self.tiles {
            if (base - cam.center).length_squared() > (cam.distance * 1.6 + 4000.).powi(2) {
                continue;
            }
            let tile = &mut self.meshes[id];
            for (dst, &(_, p)) in tile.projected.iter_mut().zip(&tile.vertices) {
                *dst = cam.project(Vec3::new(p.x + base.x, p.y, p.z + base.y));
            }
            tile.draw(out, None, false);
        }
    }
}
pub(super) struct View {
    pub center: Vec2,
    pub right: Vec2,
    pub distance: f32,
    pub pitch: f32,
    pub lift: f32,
}
impl View {
    pub fn project(&self, p: Vec3) -> Vec3 {
        let d = Vec2::new(p.x, p.z) - self.center;
        let dz = d.dot(self.right.perp());
        let (s, c) = self.pitch.sin_cos();
        let y = p.y - self.lift;
        let depth = self.distance - c * dz - s * y;
        let k = 512. / depth.max(1.);
        Vec3::new((256. + d.dot(self.right) * k).floor(), (240. + (s * dz - c * y) * 1.25 * k).floor(), depth)
    }
}

use super::super::{
    art::text,
    hud,
    menu::{adventure::Panel, Menu, Mode},
};
use kumite_game::tobal2::quest::{
    field::{Event, Place},
    items::{Item, STATS, STOCK},
    DUNGEONS,
};
const GOLD: [u8; 3] = [255, 200, 35];
const WHITE: [u8; 3] = [232, 240, 255];
const BLUE: [u8; 3] = [126, 211, 255];
fn coords(p: [i32; 2]) -> Vec2 {
    Vec2::from_array(p.map(|v| v as f32))
}
fn world(p: Vec2) -> Vec3 {
    Vec3::new(p.x, 0., p.y)
}
impl MatchScene {
    pub(crate) fn field(&mut self, root: &Path, m: &Menu) -> Result<()> {
        if m.mode != Mode::Quest {
            self.room = None;
            return Ok(());
        }
        if let Some(layout) = &m.adventure.field {
            let id = (layout.room, layout.layer);
            if self.room.as_ref().map(|r| r.id) != Some(id) {
                self.room = Some(Room::load(root, id.0, id.1)?);
            }
        }
        Ok(())
    }
    pub(crate) fn battle(&mut self, f: &Fight, m: &Menu, ready: bool) -> &[Pixel] {
        if m.mode != Mode::Quest || self.room.is_none() {
            return self.render(f, ready);
        }

        let cam = Camera::new(f);
        let mid = coords(m.adventure.anchor);
        let offset = world(mid);
        let tall = f.players.iter().map(|p| p.target(3).y.max(p.target(0).y)).fold(1800., f32::max);
        let view = View { center: mid + cam.center, right: cam.right, distance: (cam.distance * 6.5).max(tall * 2.55), pitch: 0.54, lift: tall * 0.47 };
        let out = &mut self.frame;
        if let Some(room) = &mut self.room {
            room.draw(out, &view);
        }
        out.clear_depth();
        let project = |p| view.project(p + offset);
        for (body, p) in self.bodies.iter_mut().zip(&f.players) {
            body.draw_pose(out, p, &self.stage.lights, project);
        }
        for spell in f.projectiles.iter().flatten() {
            let pt = project(spell.pos);
            out.spark(&self.hud, [pt.x as i32 - 20, pt.y as i32 - 20], 40, if spell.stone { [210, 80, 255] } else { [95, 160, 255] });
        }
        if let Some((pt, block, life)) = f.flash {
            let v = project(pt);
            hud::impact(out, &self.hud, v.x as i32, v.y as i32, block, life);
        }
        hud::draw(out, &self.hud, f, ready);
        &out.pixels
    }
    pub(crate) fn exploration(&mut self, m: &Menu, f: &Fight, tick: u32) {
        let out = &mut self.frame;
        let Some(q) = &m.progress.quest else { return };
        let a = &m.adventure;
        if q.finished() {
            out.rect([0, 0, W, H], [0; 3]);
            text(out, 136, 210, "QUEST CLEARED", GOLD);
            text(out, 210, 266, "START", WHITE);
            return;
        }
        let (Some(field), Some(room)) = (&a.field, &mut self.room) else { return };
        let center = coords(q.pos);
        let view = View {
            center,
            right: if q.place == Place::Palace { Vec2::Y } else { Vec2::X },
            distance: if q.place == Place::Town { 13000. } else { 10240. },
            pitch: if q.place == Place::Palace { 0.5 } else { 0.91 },
            lift: if q.place == Place::Palace { 1750. } else { 640. },
        };
        room.draw(out, &view);
        let bodies = &mut self.bodies;
        out.clear_depth();
        for (i, s) in field.sites.iter().enumerate() {
            if q.place == Place::Dungeon && q.defeated & (1 << i) != 0 {
                continue;
            }
            if q.place == Place::Palace {
                continue;
            }
            let anchor = world(coords(s.at));
            let p = view.project(anchor);
            if p.z < 1. || p.x < 12. || p.x > 500. || p.y < 55. || p.y > 475. {
                continue;
            }
            if let Event::Encounter(id) = s.event
                && id == f.players[1].pick.slot
            {
                let target = &f.players[1];
                let origin = world(target.pos);
                bodies[1].draw_pose(out, target, &self.stage.lights, |v| view.project(v - origin + anchor));
            } else {
                marker(out, p, s.event, tick);
            }
        }
        let player = &f.players[0];
        bodies[0].draw_pose(out, player, &self.stage.lights, |p| view.project(p - world(player.pos) + world(center)));
        let bag = &q.pack;
        hud::name(out, &self.hud, &player.name, 16, 42, false, [255, 116, 17]);
        out.rect([10, 65, 196, 17], [165, 170, 186]);
        out.rect([12, 67, 192, 13], [23, 16, 23]);
        out.rect([14, 69, 188, 9], [140, 12, 24]);
        let w = 188 * usize::from(q.hp) / usize::from(bag.max_hp);
        out.rect([14, 69, w, 9], if bag.poison > 0 && tick % 30 < 14 { [245, 46, 46] } else { [20, 228, 40] });
        out.rect([14, 70, w, 2], [151, 255, 166]);
        text(out, 220, 66, &format!("{}/{}", q.hp, bag.max_hp), [79, 248, 36]);
        out.rect([12, 87, 98, 6], [130, 15, 18]);
        out.rect([12, 87, 98 * usize::from(bag.food) / usize::from(bag.capacity), 6], GOLD);
        if q.place == Place::Dungeon {
            text(out, 17, 110, &format!("{} B{}", DUNGEONS[q.dungeon], q.floor + 1), WHITE);
            if q.key {
                text(out, 17, 132, "KEY", GOLD);
            }
        }
        match a.panel {
            Panel::Walk => {
                if a.timer > 0 {
                    bar(out, a.note);
                } else if let Some((_, event)) = field.near(q) {
                    bar(out, event.label());
                } else if q.place == Place::Inn {
                    bar(out, "ACTION  TO TOWN");
                } else if q.place == Place::Town {
                    bar(out, "HIGH  TRAVEL");
                } else if q.place == Place::Temple || q.place == Place::Store {
                    bar(out, "ACTION  TO TOWN");
                } else if q.place == Place::Dungeon {
                    bar(out, if q.key { "FIND THE STAIRS" } else { "DEFEAT AN ENEMY" });
                }
            }
            Panel::Talk => {
                window(out, 47, 93, 418, 139);
                if let Some(line) = a.lines.get(a.line) {
                    for (i, s) in line.lines().take(4).enumerate() {
                        text(out, 62, 112 + i * 25, &s.to_ascii_uppercase().chars().take(23).collect::<String>(), WHITE);
                    }
                }
                if tick % 40 < 28 {
                    text(out, 423, 209, ">", GOLD);
                }
            }
            Panel::Rest => bar(out, "RESTING"),
            Panel::Status => {
                list(out, &["ITEM", "REST", "EQUIP"], a.row, 143);
                window(out, 12, 294, 488, 156);
                for (i, stat) in STATS.iter().enumerate() {
                    let value = bag.xp[i];
                    let x = 26 + 235 * (i % 2);
                    text(out, x, 309 + (i / 2) * 23, &format!("{:<6}{:>2} {:02}", stat, 1 + value / 100, value % 100), WHITE);
                }
                text(out, 26, 409, &format!("FOOD {}/{}   GOLD {}", bag.food, bag.capacity, bag.gold), BLUE);
                if a.timer > 0 {
                    bar(out, a.note);
                }
            }
            Panel::Shop => list(out, &["BUY", "SELL"], a.row, 149),
            Panel::Travel => list(out, &[DUNGEONS[q.dungeon], "SHOP", "INN", "TEMPLE"], a.row, 152),
            state => {
                let len = if state == Panel::Equip { 5 } else { 8 };
                window(out, 40, 106, 430, 277);
                for i in 0..len {
                    let item = match state {
                        Panel::Equip => bag.gems[i],
                        Panel::Buy => Some(STOCK[i]),
                        _ => bag.bag.get(i).copied(),
                    };
                    let label = match (state, item) {
                        (Panel::Buy, Some(v)) => format!("{:<14}{} G", v.name(), v.price()),
                        (Panel::Sell, Some(v)) => format!("{:<14}{} G", v.name(), v.price() / 2),
                        (_, Some(v)) => v.name().to_owned(),
                        _ => "--".into(),
                    };
                    row(out, 53, 150 + 27 * i, &label, a.row == i);
                }
                text(
                    out,
                    61,
                    119,
                    match state {
                        Panel::Equip => "EQUIPMENT",
                        Panel::Buy => "BUY",
                        Panel::Sell => "SELL",
                        Panel::Choose(_) => "SELECT GEM",
                        _ => "ITEMS",
                    },
                    BLUE,
                );
                if a.timer > 0 {
                    bar(out, a.note);
                } else if matches!(state, Panel::Sell | Panel::Buy) {
                    bar(out, &format!("GOLD {}", bag.gold));
                } else if let Some(Item::Potion(c)) = bag.bag.get(a.row)
                    && state == Panel::Bag
                {
                    bar(out, bag.effect(*c));
                }
            }
        }
    }
}
fn marker(out: &mut Frame, p: Vec3, e: Event, tick: u32) {
    let color = match e {
        Event::Pickup(Item::Stone) => [186, 72, 255],
        Event::Pickup(_) => GOLD,
        Event::Stairs => [25, 247, 150],
        Event::Encounter(_) => [255, 36, 33],
        _ => BLUE,
    };
    let x = p.x as usize;
    let y = p.y as usize;
    if e == Event::Stairs {
        for i in 0..4 {
            out.rect([x - 9 + i * 3, y - 15 + i * 4, 18 - i * 3, 3], color);
        }
        return;
    }
    let y = y - 23 + (3. + (tick as f32 * 0.1).sin() * 3.) as usize;
    for n in 0usize..15 {
        let r = 7 - n.abs_diff(7);
        out.rect([x - r, y + n, 1 + 2 * r, 1], if n < 4 { WHITE } else { color });
    }
}
fn bar(out: &mut Frame, s: &str) {
    window(out, 34, 411, 444, 37);
    text(out, 256 - 17 * s.len().min(24) / 2, 422, s, GOLD);
}
fn window(out: &mut Frame, x: usize, y: usize, w: usize, h: usize) {
    out.rect([x, y, w, h], [204, 208, 221]);
    for i in 2..h - 2 {
        let c = 1. - i as f32 / h as f32;
        out.rect([x + 2, y + i, w - 4, 1], [(10. + c * 18.) as u8, (10. + c * 42.) as u8, (52. + c * 103.) as u8]);
    }
}
fn row(out: &mut Frame, x: usize, y: usize, s: &str, on: bool) {
    if on {
        text(out, x, y, ">", [255, 64, 32]);
    }
    text(out, x + 27, y, s, if on { GOLD } else { WHITE });
}
fn list(out: &mut Frame, items: &[&str], active: usize, y: usize) {
    window(out, 25, y, 270, items.len() * 27 + 16);
    for (i, label) in items.iter().enumerate() {
        row(out, 36, y + 13 + i * 27, label, i == active);
    }
}
