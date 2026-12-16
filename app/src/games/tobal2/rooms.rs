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
    art::{small, text},
    hud,
    menu::{adventure::Panel, Menu, Mode},
};
use kumite_game::tobal2::quest::{
    field::{Event, Place},
    items::{Item, Pack, STATS, STOCK},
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
            right: if q.place == Place::Palace { Vec2::NEG_Y } else { Vec2::X },
            distance: match q.place {
                Place::Palace => 6150.,
                Place::Inn => 8130.,
                Place::Town => 13000.,
                _ => 10240.,
            },
            pitch: if q.place == Place::Palace { 0.42 } else { 0.91 },
            lift: match q.place {
                Place::Palace => 2530.,
                Place::Inn => 3470.,
                _ => 640.,
            },
        };
        room.draw(out, &view);
        let bodies = &mut self.bodies;
        out.clear_depth();
        for (i, s) in field.sites.iter().enumerate() {
            if q.place == Place::Dungeon && q.defeated & (1 << i) != 0 {
                continue;
            }
            if q.place == Place::Palace || a.panel != Panel::Walk || (q.place == Place::Inn && !q.moving && field.near(q).is_none()) {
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
        bodies[0].draw_pose(out, player, &self.stage.lights, |p| {
            let local = p - world(player.pos);
            let oriented = if q.place == Place::Palace { Vec3::new(local.z, local.y, -local.x) } else { local };
            view.project(oriented + world(center))
        });
        if q.place == Place::Palace {
            dialogue(out, a.lines.get(a.line).map(String::as_str), tick);
            return;
        }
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
                } else if q.place == Place::Town {
                    bar(out, "HIGH  TRAVEL");
                } else if q.place == Place::Temple || q.place == Place::Store {
                    bar(out, "ACTION  TO TOWN");
                } else if q.place == Place::Dungeon {
                    bar(out, if q.key { "FIND THE STAIRS" } else { "DEFEAT AN ENEMY" });
                }
            }
            Panel::Talk => dialogue(out, a.lines.get(a.line).map(String::as_str), tick),
            Panel::Rest => bar(out, "RESTING"),
            Panel::Status => {
                status(out, bag, a.row, (a.timer > 0).then_some(a.note));
                // Keep the equipment figure in its own small viewport.
                out.clear_depth();
                let height = (player.target(3).y.max(player.target(0).y) + 200.).max(1500.);
                bodies[0].draw_pose(out, player, &self.stage.lights, |p| {
                    let local = p - world(player.pos);
                    let d = Vec2::new(local.x, local.z);
                    let x = d.dot(player.face.perp());
                    let z = d.dot(player.face);
                    Vec3::new((166. - x * 72. / height).clamp(132., 200.), (446. - local.y * 78. / height).clamp(362., 447.), 4096. - z)
                });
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
fn dialogue(out: &mut Frame, page: Option<&str>, tick: u32) {
    let lines = page.unwrap_or_default();
    let n = lines.lines().map(|l| l.chars().count()).max().unwrap_or(0).clamp(12, 23);
    let w = n * 17 + 42;
    window(out, 43, 106, w, 144);
    for (i, s) in lines.lines().take(5).enumerate() {
        text(out, 62, 117 + i * 24, s, WHITE);
    }
    if tick % 40 < 28 {
        for i in 0..8 {
            out.rect([43 + w - 24 + i, 233 + i, 16 - 2 * i, 1], WHITE);
        }
    }
}

fn status(out: &mut Frame, bag: &Pack, choice: usize, note: Option<&str>) {
    list_with_width(out, &["Item", "Rest", "Equip"], choice, 158, 132);
    window(out, 12, 302, 488, 34);
    let hint = ["Manage items in the bag.", "Rest to recover HP.", "Change your equipment."];
    text(out, 27, 312, note.unwrap_or(hint[choice]), WHITE);
    out.rect([0, 338, 512, 116], [0, 0, 6]);
    const LINES: [u8; 3] = [28, 70, 174];
    // The left and right sides of the body use separate experience counters.
    for (column, parts) in [[0, 2, 4, 6], [1, 3, 5, 7]].iter().enumerate() {
        let x = column * 206;
        small(out, x + 65, 339, "LV EXP", BLUE);
        for (index, &part) in parts.iter().enumerate() {
            let y = 356 + index * 24;
            let xp = bag.xp[part];
            out.rect([x, y, 128, 22], LINES);
            out.rect([x + 1, y + 1, 126, 20], [0, 0, 12]);
            out.rect([x + 60, y, 1, 22], LINES);
            out.rect([x + 91, y, 1, 22], LINES);
            small(out, x + 3, y + 4, STATS[part], BLUE);
            small(out, x + 66, y + 4, &format!("{:>2}", 1 + xp / 100), WHITE);
            small(out, x + 98, y + 4, &format!("{:>2}", xp % 100), WHITE);
        }
    }
    small(out, 341, 343, "GEM", BLUE);
    for (i, gem) in bag.gems.iter().enumerate() {
        let x = 374 + i * 27;
        out.rect([x, 338, 26, 25], LINES);
        out.rect([x + 1, 339, 24, 23], [0, 0, 12]);
        if let Some(stone) = gem {
            let color = match stone {
                Item::Jade => [31, 234, 168],
                Item::Ruby => [238, 62, 80],
                Item::Amber => GOLD,
                _ => [156, 85, 186],
            };
            diamond(out, x + 13, 350, color);
        }
    }
    let seconds = bag.elapsed_seconds();
    let values = [("FOOD", format!("{}/{}", bag.food, bag.capacity)), ("GOLD", bag.gold.to_string()), ("TIME", format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60))];
    for (i, (label, value)) in values.into_iter().enumerate() {
        let y = 367 + i * 29;
        out.rect([338, y, 170, 27], LINES);
        out.rect([339, y + 1, 168, 25], [0, 0, 12]);
        small(out, 342, y + 6, label, BLUE);
        small(out, 500 - 9 * value.len(), y + 6, &value, WHITE);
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
    diamond(out, x, y, color);
}
fn diamond(out: &mut Frame, x: usize, y: usize, color: [u8; 3]) {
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
    list_with_width(out, items, active, y, 270);
}
fn list_with_width(out: &mut Frame, items: &[&str], active: usize, y: usize, width: usize) {
    window(out, 25, y, width, items.len() * 27 + 16);
    for (i, label) in items.iter().enumerate() {
        row(out, 36, y + 13 + i * 27, label, i == active);
    }
}

impl MatchScene {
    pub(crate) fn party_frame(&mut self, root: &Path, party: &crate::games::tobal2::party::Party, art: &crate::games::tobal2::art::Art) -> Result<&[Pixel]> {
        use kumite_game::tobal2::fight::STARTERS;
        let (battle, heroes, stage, walking, tick) = party.drawing();
        let Some(g) = battle else {
            self.frame.pixels.copy_from_slice(&art.select);
            for (i, p) in party.selection().iter().enumerate() {
                if let Some(f) = STARTERS.get(p.slot) {
                    let x = 55 + (i % 2) * 242;
                    let y = 120 + (i / 2) * 139;
                    self.frame.sprite(&self.hud, Page { page: 141, clut: f.palette_row * 64 }, [x as i32, y as i32], f.portrait, [56, 70], [128; 3]);
                }
            }
            return Ok(&self.frame.pixels);
        };
        if let Some(m) = heroes.first() {
            self.field(root, m)?;
        } else {
            self.environment(root, stage)?;
        }
        self.party.truncate(g.players.len());
        let mut places = Vec::new();
        for (i, a) in g.players.iter().enumerate() {
            if self.party.len() <= i {
                self.party.push((a.model, Body::load(root, a.model)?));
            } else if self.party[i].0 != a.model {
                self.party[i] = (a.model, Body::load(root, a.model)?);
            }
            let pos = if walking { coords(heroes[i].progress.quest.as_ref().context("Missing hero")?.pos) } else { a.pos };
            places.push(pos);
        }
        let out = &mut self.frame;
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        for (pos, a) in places.iter().zip(&g.players) {
            if a.hp > 0 || walking || g.ended > 0 {
                lo = lo.min(*pos);
                hi = hi.max(*pos);
            }
        }
        let center = lo.midpoint(hi);
        let half = (hi - lo) * 0.5;
        let height = g.players.iter().map(|p| p.target(3).y.max(p.target(0).y)).fold(1750., f32::max);
        let span = ((half.x + 620.) * 2.35 + half.y).max(4100. + half.y).max(height * 2.85);
        let cam = Camera { center, right: Vec2::X, distance: span * (768. / 4112.) };
        let offset = heroes.first().filter(|_| !walking).map_or(Vec2::ZERO, |m| coords(m.adventure.anchor));
        let view = View {
            center: center + offset,
            right: Vec2::X,
            distance: if walking { span.max(7600.).max(half.y * 4.55 + 4700.) } else { span * 1.18 },
            pitch: if walking { 0.87 } else { 0.51 },
            lift: 800.,
        };
        let project = |p| if heroes.is_empty() { cam.actor(p) } else { view.project(p + world(offset)) };
        if heroes.is_empty() {
            self.stage.draw(out, &cam);
        } else if let Some(room) = &mut self.room {
            room.draw(out, &view);
        } else {
            out.rect([0, 0, W, H], [0; 3]);
        }
        out.clear_depth();
        if walking && let Some(field) = &heroes[0].adventure.field {
            let taken = heroes[0].progress.quest.as_ref().context("Missing hero")?.defeated;
            for (i, s) in field.sites.iter().enumerate() {
                let p = project(world(coords(s.at)));
                if taken & (1u64.checked_shl(i as u32).unwrap_or(0)) == 0 && p.z > 1. && (15.0..495.).contains(&p.x) && (32.0..446.).contains(&p.y) {
                    marker(out, p, s.event, tick);
                }
            }
        }
        for (i, ((_, body), a)) in self.party.iter_mut().zip(&g.players).enumerate() {
            if a.hp == 0 && g.ended == 0 {
                continue;
            }
            let shift = world(places[i] - a.pos);
            body.draw_pose(out, a, &self.stage.lights, |v| project(v + shift));
            let tag = project(a.target(3) + shift + Vec3::Y * if walking { 870. } else { 480. });
            if tag.z > 1. && (14.0..490.).contains(&tag.x) && (52.0..450.).contains(&tag.y) {
                let name = if !heroes.is_empty() && i == heroes.len() { "CPU".into() } else { format!("P{}", i + 1) };
                small(out, tag.x as usize - 8, tag.y as usize, &name, [GOLD, BLUE, [210, 250, 100], [255, 130, 200], WHITE][i]);
            }
        }
        for p in g.missiles.iter().flatten() {
            let pt = project(p.pos);
            out.spark(&self.hud, [pt.x as i32 - 20, pt.y as i32 - 20], 40, if p.stone { [210, 80, 255] } else { [95, 160, 255] });
        }
        if let Some((pt, block, life)) = g.flash {
            let v = project(pt);
            hud::impact(out, &self.hud, v.x as i32, v.y as i32, block, life);
        }
        Ok(&out.pixels)
    }
}
