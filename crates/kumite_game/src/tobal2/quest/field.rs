//! Runtime Quest positions are saved in PS1 motion units. Rebuild the
//! terrain from the pack when entering a room or loading a save.
use super::{items::Item, Quest};
use anyhow::{ensure, Context, Result};
use ok_tobal2_converter::quest::{records, Scene, TILE};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, VecDeque},
    path::Path,
};
pub type Point = [i32; 2];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    Palace,
    Inn,
    Town,
    Store,
    Temple,
    #[default]
    Dungeon,
}
impl Place {
    pub fn name(self) -> &'static str {
        match self {
            Self::Palace => "PALACE",
            Self::Inn => "INN",
            Self::Town => "TAGARO",
            Self::Store => "SHOP",
            Self::Temple => "TEMPLE",
            Self::Dungeon => "DUNGEON",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Travel(Place),
    Talk,
    Shop,
    Rest,
    Purify,
    Stairs,
    Encounter(usize),
    Pickup(Item),
}
impl Event {
    pub fn label(self) -> &'static str {
        match self {
            Self::Travel(p) => p.name(),
            Self::Talk => "TALK",
            Self::Shop => "TRADE",
            Self::Rest => "REST",
            Self::Purify => "LIFT CURSE",
            Self::Stairs => "DESCEND",
            Self::Encounter(_) => "FIGHT",
            Self::Pickup(i) => i.name(),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub at: Point,
    pub event: Event,
}
#[derive(Debug)]
pub struct Field {
    pub room: usize,
    pub layer: usize,
    pub spawn: Point,
    pub sites: Vec<Site>,
    walkable: BTreeSet<Point>,
}
fn center([x, y]: Point) -> Point {
    [x * TILE, y * TILE]
}
pub fn distance(a: Point, b: Point) -> i64 {
    let x = i64::from(a[0]) - i64::from(b[0]);
    let y = i64::from(a[1]) - i64::from(b[1]);
    x * x + y * y
}
fn component(tiles: &BTreeSet<Point>, start: Point) -> Vec<Point> {
    let mut seen = BTreeSet::from([start]);
    let mut todo = VecDeque::from([start]);
    let mut order = Vec::new();
    while let Some(p @ [x, z]) = todo.pop_front() {
        order.push(p);
        for next in [[x + 1, z], [x - 1, z], [x, z + 1], [x, z - 1]] {
            if tiles.contains(&next) && seen.insert(next) {
                todo.push_back(next);
            }
        }
    }
    order
}
impl Field {
    pub fn load(root: &Path, q: &Quest) -> Result<Self> {
        let room = q.room();
        let [_, _, file] = records(room).context("Invalid Quest room")?;
        let raw = kumite_fs::read(&root.join(format!("raw/{file:04}.bin"))).context("Convert your disc again for Quest maps")?;
        let scene = Scene::read(&raw)?;
        let mut floors = Vec::new();
        for (index, floor) in scene.floors.iter().enumerate() {
            let mut tiles = floor.tiles().map(|(x, y, _, _)| [x as i32, y as i32]).collect::<BTreeSet<_>>();
            if q.place == Place::Inn {
                tiles.retain(|p| p[1] >= 10);
            }
            let mut best = vec![];
            while let Some(&start) = tiles.first() {
                let group = component(&tiles, start);
                for p in &group {
                    tiles.remove(p);
                }
                if group.len() > best.len() {
                    best = group;
                }
            }
            if best.len() >= 4 {
                floors.push((index, best));
            }
        }
        ensure!(!floors.is_empty(), "No connected area in Quest room {room}");
        let (layer, tiles) = floors.swap_remove(usize::from(q.floor) % floors.len());
        let walkable = tiles.iter().copied().collect();
        let mut order = component(&walkable, *tiles.last().context("Empty room")?);
        if q.place == Place::Dungeon {
            // Entry 1 is a stair opening on the template maps. Do not start
            // inside its shaft, even on floors with the opposite orientation.
            let floor = &scene.floors[layer];
            let shaft = |[x, y]: Point| floor.cells[(y as usize * floor.width + x as usize) * 17] == 1;
            if shaft(order[0]) || (!shaft(order[order.len() - 1]) && q.seed & 1 != 0) {
                order.reverse();
            }
            if order.len() > 5 && shaft(order[0]) {
                order.remove(0);
            }
        }
        let mut sites = Vec::new();
        let mut spawn = center(order[0]);
        let mut add = |at, event| sites.push(Site { at, event });
        match q.place {
            Place::Palace => {
                spawn = center([4, 5]);
                add(spawn, Event::Talk);
            }
            Place::Inn => {
                spawn = [8 * TILE - 1330, 10 * TILE + 1450];
                add([8 * TILE - 700, 11 * TILE + 570], Event::Travel(Place::Town));
                add([7 * TILE + 460, 10 * TILE], Event::Rest);
                add([7 * TILE + 460, 11 * TILE], Event::Talk);
            }
            Place::Town => {
                spawn = center([14, 10]);
                for (at, location) in [([14, 9], Place::Dungeon), ([15, 10], Place::Store), ([13, 10], Place::Inn), ([14, 11], Place::Temple)] {
                    add(center(at), Event::Travel(location));
                }
                add(center([14, 7]), Event::Talk);
            }
            Place::Temple | Place::Store => {
                spawn = center(order[order.len() / 2]);
                add(spawn, if q.place == Place::Store { Event::Shop } else { Event::Purify });
                add(center(order[0]), Event::Travel(Place::Town));
                add(center(order[order.len() - 1]), Event::Talk);
            }
            Place::Dungeon => {
                let n = order.len();
                let pool = q.pool();
                let seed = q.seed as usize;
                let slot = |i| super::monster(pool[(seed % pool.len() + i) % pool.len()]);
                add(center(order[n / 2]), Event::Encounter(slot(0)));
                add(center(order[1]), Event::Pickup(Item::Stone));
                add(center(order[n - 1]), Event::Stairs);
                add(spawn, Event::Travel(Place::Town));
                if n >= 6 {
                    add(center(order[n - 2]), Event::Pickup(Item::Meat));
                }
                if n >= 10 {
                    add(center(order[n / 4]), Event::Pickup(Item::Potion((seed >> 2) as u8 % 4)));
                    add(center(order[3 * n / 4]), Event::Encounter(slot(1)));
                }
                if n >= 14 {
                    let items = [Item::Ruby, Item::Jade, Item::Amber, Item::Rotten, Item::Fruit, Item::Cursed, Item::Stone];
                    add(center(order[n / 3]), Event::Pickup(items[(seed >> 5) % items.len()]));
                }
            }
        }
        let field = Self { room, layer, spawn, sites, walkable };
        ensure!(field.valid(spawn) && field.sites.iter().all(|s| field.valid(s.at)), "Invalid Quest placement {room}");
        Ok(field)
    }
    pub fn valid(&self, [x, z]: Point) -> bool {
        if !(0..=64 * TILE).contains(&x) || !(0..=64 * TILE).contains(&z) {
            return false;
        }
        if self.room == 13 && (!(7 * TILE - 300..=8 * TILE - 590).contains(&x) || !(10 * TILE - 680..=11 * TILE + 780).contains(&z)) {
            return false;
        }
        [-420, 420].into_iter().all(|dx| [-420, 420].into_iter().all(|dz| self.walkable.contains(&[(x + dx + TILE / 2) / TILE, (z + dz + TILE / 2) / TILE])))
    }
    pub fn near(&self, q: &Quest) -> Option<(usize, Event)> {
        self.sites
            .iter()
            .enumerate()
            .filter(|(i, _)| q.place != Place::Dungeon || q.defeated & (1 << i) == 0)
            .map(|(i, s)| (distance(q.pos, s.at), i, s.event))
            .filter(|(d, _, _)| *d <= 2250 * 2250)
            .min_by_key(|a| a.0)
            .map(|(_, i, e)| (i, e))
    }
}
impl Quest {
    pub fn room(&self) -> usize {
        match self.place {
            Place::Palace => 9,
            Place::Inn => 13,
            Place::Town => 26,
            Place::Store => 14,
            Place::Temple => 16,
            Place::Dungeon => match self.dungeon {
                0 => 10,
                1 => 28,
                2 => 23,
                3 => 15,
                4 => 35,
                5 => 19,
                6 => 30,
                _ => [38, 33, 28, 15, 23, 19, 30, 44][usize::from(self.floor / 5).min(7)],
            },
        }
    }
    pub fn walk(&mut self, field: &Field, dx: i32, dz: i32) {
        self.moving = false;
        if dx == 0 && dz == 0 {
            return;
        }
        self.face = [dx.signum(), dz.signum()];
        let amount = if dx != 0 && dz != 0 { 114 } else { 162 };
        for (i, d) in self.face.into_iter().enumerate() {
            if d == 0 {
                continue;
            }
            let mut next = self.pos;
            next[i] += d * amount;
            if field.valid(next) {
                self.pos = next;
                self.moving = true;
            }
        }
    }
    pub fn visit(&mut self, p: Place) {
        self.place = p;
        self.pos = [0; 2];
        self.face = [0, -1];
        self.moving = false;
        self.pending = None;
    }
    pub fn descend(&mut self) {
        if self.place != Place::Dungeon || !self.key || self.finished() || self.boss() || self.pending.is_some() {
            return;
        }
        self.floor += 1;
        if self.dungeon == 4 && self.boss() {
            self.pack.keys |= 1 << self.dungeon;
            self.dungeon += 1;
            self.floor = 0;
            self.visit(Place::Town);
        }
        self.reset();
    }
    pub fn collect(&mut self, index: usize, item: Item) -> bool {
        if index >= 64 || self.defeated & (1 << index) != 0 || !self.pack.insert(item) {
            return false;
        }
        self.defeated |= 1 << index;
        true
    }
    pub fn stones(&self) -> usize {
        usize::from(self.stones) + self.pack.bag.iter().filter(|i| **i == Item::Stone).count()
    }
    pub fn throw(&mut self) {
        if self.stones > 0 {
            self.stones -= 1;
        } else if let Some(i) = self.pack.bag.iter().position(|i| *i == Item::Stone) {
            self.pack.bag.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Progress, DEPTH};
    use super::*;
    #[test]
    fn held_input_stops_at_an_edge_and_slides_along_it() {
        let field = Field { room: 10, layer: 0, spawn: center([2, 2]), sites: Vec::new(), walkable: BTreeSet::from([[2, 2], [2, 3]]) };
        let mut q = Quest::new(0, 5);
        q.visit(Place::Dungeon);
        q.pos = field.spawn;
        for _ in 0..36 {
            q.walk(&field, 1, 1);
            assert!(field.valid(q.pos));
        }
        assert!(q.pos[0] < 2 * TILE + TILE / 2 - 400 && q.pos[1] >= 3 * TILE);
        q.walk(&field, 0, 0);
        assert!(!q.moving);
    }
    #[test]
    fn old_grid_save_keeps_progress_and_resets_only_obsolete_positions() -> Result<()> {
        let mut p: Progress = serde_json::from_str(
            r#"{"controlled":[13],"quest":{"hero":1,"dungeon":2,"floor":3,"phase":0,"cell":48,"stones":4,"hp":97,"native_health":true,"experience":12,"key":true,"seed":163,"defeated":281474976710656}}"#,
        )?;
        p.sanitize();
        assert!(p.available(13));
        let q = p.quest.as_ref().context("quest")?;
        assert_eq!((q.dungeon, q.floor, q.stones(), q.hp, q.experience), (2, 3, 4, 97, 12));
        assert_eq!(q.place, Place::Dungeon);
        assert!(q.key);
        assert_eq!(q.defeated, 0);
        Ok(())
    }
    #[test]
    #[ignore = "requires OK_TOBAL2_EXPORT"]
    fn every_floor_connects_hero_enemy_key_and_stairs() -> Result<()> {
        let path = std::path::PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("disc")?);
        let mut q = Quest::new(0, 0);
        for place in [Place::Inn, Place::Town, Place::Temple, Place::Store, Place::Palace] {
            q.visit(place);
            let field = Field::load(&path, &q)?;
            assert!(field.valid(field.spawn));
            assert!(!field.sites.is_empty());
        }
        q.visit(Place::Dungeon);
        for seed in [12, 111] {
            q.seed = seed;
            for (index, depth) in DEPTH.iter().copied().enumerate() {
                q.dungeon = index;
                for floor in 0..depth {
                    q.floor = floor;
                    let field = Field::load(&path, &q)?;
                    let reachable = component(&field.walkable, field.spawn.map(|n| n / TILE));
                    let unique: BTreeSet<_> = field.sites.iter().map(|site| site.at).collect();
                    assert_eq!(unique.len(), field.sites.len(), "dungeon {index} floor {floor}");
                    for site in &field.sites {
                        assert!(reachable.contains(&site.at.map(|n| n / TILE)));
                        if let Event::Encounter(id) = site.event {
                            assert!(q.pool().iter().any(|n| super::super::monster(*n) == id));
                        }
                    }
                    assert!(field.sites.iter().any(|s| s.event == Event::Stairs));
                    q.key = false;
                    q.descend();
                    assert_eq!(q.floor, floor);
                }
            }
        }
        Ok(())
    }
}
