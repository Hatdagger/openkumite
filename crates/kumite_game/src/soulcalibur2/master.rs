//! Weapon Master. Read the story, objectives and shop inventory from the
//! private disc export. Progress stores only ids, earned gold and experience.
use super::{data, Action, Fight, Pad, LIFE, LIMIT};
use anyhow::{ensure, Context, Result};
use ok_soulcalibur2_converter::{archive::sections, FIGHTER_IDS};
use serde::{Deserialize, Serialize};
use std::path::Path;

mod shop;
mod tables;
pub use shop::offer;
pub use tables::{Battle, Dungeon, Encounter, Mission, CELLS, WIDTH};

pub const PLACES: usize = 58;
pub const COUNT: usize = PLACES * 2;
// Main, sub and extra chapters. Indices refer to the location directory.
const START: [usize; 16] = [0, 3, 6, 10, 15, 17, 23, 26, 32, 36, 39, 40, 44, 47, 52, 55];
pub fn chapter(index: usize) -> usize {
    START.partition_point(|&first| first <= index % PLACES) - 1
}
pub fn number(index: usize) -> usize {
    index % PLACES - START[chapter(index)] + 1
}

fn strings(data: &[u8], expected: usize) -> Result<Vec<String>> {
    let word = |i: usize| -> Result<usize> { Ok(u32::from_le_bytes(data.get(i..i + 4).context("short string table")?.try_into()?) as usize) };
    ensure!(word(0)? == 1 && word(4)? == expected, "unexpected text directory");
    (0..expected)
        .map(|i| {
            let base = 8 + expected * 4;
            let bytes = data.get(base + word(8 + i * 4)?..).context("text outside directory")?;
            let end = bytes.iter().position(|b| *b == 0).context("unterminated text")?;
            ensure!(end < 8192, "oversized text");
            let msg = String::from_utf8_lossy(&bytes[..end]);
            let mut clean = String::new();
            let mut it = msg.chars().peekable();
            while let Some(c) = it.next() {
                if c == '#' && it.peek().is_some_and(char::is_ascii_digit) {
                    it.next();
                    continue;
                }
                clean.push(if c.is_control() { ' ' } else { c });
            }
            Ok(clean.split_whitespace().collect::<Vec<_>>().join(" "))
        })
        .collect()
}
pub struct Book {
    pub missions: Vec<Mission>,
    pub titles: Vec<String>,
    pub map: Vec<String>,
    pub objectives: Vec<String>,
    pub weapons: Vec<Vec<String>>,
}
impl Book {
    pub fn read(root: &Path) -> Result<Self> {
        let story = data::record(root, 2, 241)?;
        let parts = sections(&story);
        ensure!(parts.len() == 2, "expected both Weapon Master directories");
        let titles = strings(parts[0], 48)?;
        let map = strings(parts[1], 214)?;
        let text = data::record(root, 2, 26)?;
        let lines = strings(sections(&text).get(7).context("missing mission text")?, 215)?;
        let objectives = lines[97..97 + COUNT].to_vec();
        let names = strings(&data::record(root, 2, 399)?, 537)?;
        let index = data::record(root, 2, 242)?;
        ensure!(index.starts_with(b"wpg\0") && index.len() == 2036, "invalid weapon index");
        let mut weapons = vec![vec![]; 24];
        for (group, chunk) in index[24..].chunks(96).enumerate() {
            let Some(slot) = FIGHTER_IDS.iter().position(|&x| x == chunk[0]) else { continue };
            for (i, record) in chunk.chunks(8).enumerate() {
                ensure!(record.len() >= 3 && record[1] as usize == i && record[2] < 12, "invalid weapon order");
                weapons[slot].push(names[12 * group + i].clone());
            }
        }
        let missions = tables::read(&sections(&data::record(root, 2, 5)?))?;
        Ok(Self { titles, map, objectives, weapons, missions })
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    cleared: [u64; 2],
    pub gold: u32,
    pub xp: u32,
    owned: [u16; 24],
    equipped: [u8; 24],
    passage: bool,
}
impl Progress {
    pub fn level(&self) -> u32 {
        (1 + self.xp / 1000).min(99)
    }
    pub fn done(&self, id: usize) -> bool {
        id < COUNT && self.cleared[id / PLACES] & (1 << (id % PLACES)) != 0
    }
    pub fn open(&self, id: usize) -> bool {
        if id >= COUNT {
            return false;
        }
        if id >= PLACES && (!self.done(38) || !self.done(id - PLACES)) {
            return false;
        }
        if self.done(id) {
            return true;
        }
        match id % PLACES {
            0 => true,
            39 => self.done(8),
            40 => self.passage,
            44 => self.done(27),
            47 => self.done(46),
            52 => self.done(35 + PLACES),
            55 => self.done(50),
            _ => self.done(id - 1),
        }
    }
    pub fn unlocked(&self, slot: usize) -> bool {
        match slot {
            9 => self.done(5),
            18 => self.done(6),
            12 => self.done(9),
            5 => self.done(14),
            1 => self.done(19),
            22 => self.done(39 + PLACES),
            21 => self.done(45 + PLACES),
            20 => (0..COUNT).all(|i| self.done(i)),
            _ => false,
        }
    }
    pub fn owned(&self, slot: usize, item: usize) -> bool {
        slot < 24 && item < 12 && (item < 2 || self.owned[slot] & (1 << item) != 0)
    }
    pub fn weapon(&self, slot: usize) -> usize {
        let item = usize::from(self.equipped.get(slot).copied().unwrap_or(0));
        if self.owned(slot, item) {
            item
        } else {
            0
        }
    }
    /// Restore prizes for existing saves too. Neither revisiting a cleared
    /// mission nor loading the same profile can give extra gold or auto-equip it.
    pub fn restore_prizes(&mut self, book: &Book) {
        for (id, mission) in book.missions.iter().enumerate() {
            if self.done(id)
                && let Some((fighter, weapon)) = mission.weapon_prize
            {
                self.owned[fighter] |= 1 << weapon;
            }
        }
    }
    pub fn purchase(&mut self, location: usize, slot: usize, item: usize) -> bool {
        if !self.open(location) || !matches!(slot, 0..=17 | 23) || item >= 12 {
            return false;
        }
        if !self.owned(slot, item) {
            let Some(gold) = offer(location, slot, item).and_then(|price| self.gold.checked_sub(price)) else { return false };
            self.gold = gold;
            self.owned[slot] |= 1 << item;
        }
        self.equipped[slot] = item as u8;
        true
    }
    pub fn complete(&mut self, id: usize, xp: u32, gold: u32) -> (u32, u32) {
        if !self.open(id) {
            return (0, 0);
        }
        if id % PLACES == 12 && self.done(12) && self.level() >= 72 {
            self.passage = true;
        }
        self.xp = self.xp.saturating_add(xp);
        self.gold = self.gold.saturating_add(gold);
        self.cleared[id / PLACES] |= 1 << (id % PLACES);
        (xp, gold)
    }
}

#[derive(Clone, Default)]
pub struct Challenge {
    pub limit: usize,
    pub max_life: [i32; 2],
    pub id: usize,
    pub hits: u8,
    pub bomb: usize,
    pub exercise: usize,
    pub impacts: u8,
    numb: u8,
    down: [bool; 2],
    wall: [bool; 2],
    window: u8,
    airborne: bool,
    health: i32,
    pub goal_hits: u8,
}
impl Challenge {
    pub fn start(f: &mut Fight, id: usize) {
        Self::configure(f, id, LIMIT, [LIFE; 2]);
    }
    pub fn configure(f: &mut Fight, id: usize, limit: usize, hp: [i32; 2]) {
        f.target_wins = 1;
        for (actor, life) in f.actors.iter_mut().zip(hp) {
            actor.life = life.max(1);
        }
        f.mission = Some(Self { id, limit: limit.max(1), max_life: hp.map(|v| v.max(LIFE)), ..Self::default() });
    }
    pub fn hide_body(&self) -> bool {
        matches!(self.id % PLACES, 32 | 34)
    }
    pub fn wall_goal(&self) -> bool {
        matches!(self.id, 28 | 81 | 86)
    }
    pub fn air_goal(&self) -> bool {
        self.id % PLACES == 29 || self.id == PLACES + 49
    }
    pub(super) fn before(&mut self, f: &mut Fight, pads: &mut [Pad; 2]) {
        self.health = f.actors[1].life;
        self.airborne = f.actors[1].airborne();
        self.window = self.window.saturating_sub(1);
        let m = self.id % PLACES;
        if self.id == 0 {
            pads[1] = Pad::default();
        }
        if self.numb != 0 {
            self.numb -= 1;
            pads[0] = Pad::default();
        }
        if self.id == 66 {
            pads[1] = Pad { buttons: 8, ..Default::default() };
        }
        if self.id == 111 {
            pads[0].buttons &= !8;
        }
        if m == 13 && pads[1].buttons & 3 != 0 {
            pads[1].buttons = if self.id >= PLACES { 1 } else { 2 };
        }
        if m == 24 {
            for p in pads {
                p.buttons &= !8;
            }
        }
        if (matches!(m, 4 | 29 | 33) && self.id != 91) || matches!(self.id, 64 | 105) {
            for i in 0..2 {
                let p = &mut f.actors[i];
                let prev = p.position;
                if m == 4 {
                    p.position.x += 0.012;
                }
                if m == 33 {
                    p.position.x += if i == 0 { 0.016 } else { -0.016 };
                }
                if self.id == 105 {
                    p.position.x += if i == 0 { -0.012 } else { 0.012 };
                }
                if (m == 29 || self.id == 64) && p.airborne() {
                    p.response.wind();
                }
                f.arena.block_walls(prev, &mut p.position);
            }
        }
    }
    pub(super) fn after(&mut self, f: &mut Fight) {
        let m = self.id % PLACES;
        let extra = self.id >= PLACES;
        if self.id == 0 {
            const KEYS: [u8; 6] = [1, 2, 4, 8, 9, 10];
            if KEYS.get(self.exercise) == Some(&f.actors[0].input.buttons()) {
                self.exercise += 1;
            }
            if self.exercise < KEYS.len() && (f.time >= self.limit || f.ring_out[1]) {
                f.actors[0].life = 0;
                f.actors[1].life = LIFE;
                return;
            }
            f.actors[1].life = if self.exercise >= KEYS.len() { 0 } else { LIFE };
            if !f.ring_out[0] {
                f.actors[0].life = LIFE;
            }
        }
        for (i, p) in f.actors.iter_mut().enumerate() {
            if f.ring_out[i] {
                continue;
            }
            let wall = p.response.wall && !self.wall[i];
            self.wall[i] = p.response.wall;
            if wall && i == 1 {
                self.window = 36;
            }
            if wall && matches!(self.id, 7 | 23 | 65 | 106) {
                p.life = (p.life - 45).max(0);
            }
            if let Some(hit) = f.impacts[i].as_ref().filter(|h| h.age == 0) {
                if i == 0 && hit.deflected {
                    self.impacts = self.impacts.saturating_add(1);
                }
                if !hit.guarded && !hit.deflected {
                    self.bomb = i;
                    if i == 1 && (self.wall_goal() && self.window > 0 || self.air_goal() && self.airborne) {
                        self.goal_hits = self.goal_hits.saturating_add(1);
                    }
                    if i == 1 {
                        self.hits = self.hits.saturating_add(1);
                    }
                    if i == 0 && self.id == 9 {
                        self.numb = 18;
                    }
                    if m == 8 && !extra && hit.contact.is_none() {
                        p.life = (p.life - hit.damage).max(0);
                    }
                    if matches!(m, 27 | 48) || matches!(self.id, 47 | 51) {
                        p.response.boost();
                    }
                    if m == 49 || matches!(self.id, 58 | 85) {
                        p.response.lift();
                    }
                }
                if i == 0 && hit.guarded && (m == 19 || matches!(self.id, 26 | 108)) {
                    p.life = (p.life - hit.damage / 3).max(0);
                }
            }
            if p.downed() && !self.down[i] {
                match self.id {
                    7 | 23 | 65 | 106 => p.life = (p.life - 45).max(0),
                    44 | 102 => p.life = 0,
                    _ => {}
                }
            }
            self.down[i] = p.downed();
            if self.id == 91 && p.downed() && i == 0 {
                p.life = 0;
            }
            if matches!(self.id, 52 | 79) && f.time.is_multiple_of(150) && !p.airborne() && p.action != Action::Crouch {
                p.life = (p.life - 25).max(0);
            }
        }
        let landed = f.impacts[0].as_ref().filter(|h| h.age == 0 && !h.guarded && !h.deflected);
        if !extra
            && m == 21
            && let Some(hit) = landed
            && f.actors[1].life > 0
        {
            f.actors[1].life = (f.actors[1].life + hit.damage / 2).min(LIFE);
        }
        if (m == 31 || matches!(self.id, 79 | 84 | 113)) && f.time.is_multiple_of(15) && f.actors[1].life > 0 {
            f.actors[1].life = (f.actors[1].life + 2).min(self.max_life[1]);
        }
        if (m == 45 || matches!(self.id, 27 | 75)) && f.time.is_multiple_of(25) {
            f.actors[0].life = (f.actors[0].life - 2).max(0);
        }
        if f.ring_out[0] {
            return;
        }
        if m == 3 || m == 10 || self.id == 20 {
            let success = match m {
                3 => self.hits >= 20,
                20 => self.impacts > 0,
                _ => self.bomb == 1,
            };
            if f.time >= self.limit || success && m == 20 || f.ring_out[1] {
                if success && f.actors[0].life > 0 {
                    f.actors[1].life = 0;
                } else {
                    f.actors[0].life = 0;
                    f.actors[1].life = 1;
                }
            } else {
                f.actors[1].life = LIFE;
            }
        }
        if self.wall_goal() || self.air_goal() {
            let legal = if self.wall_goal() { self.window > 0 } else { self.airborne };
            if !legal && !f.ring_out[1] {
                f.actors[1].life = self.health;
            }
            if (f.time >= self.limit || f.ring_out[1]) && self.goal_hits == 0 {
                f.actors[0].life = 0;
                f.actors[1].life = 1;
            }
        }
        if matches!(m, 6 | 48) && !f.ring_out[1] {
            f.actors[1].life = LIFE;
            if f.time >= self.limit {
                f.actors[0].life = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_directories_are_rejected() {
        assert!(tables::read(&[]).is_err());
        let mut d = [0; 2428];
        d[..4].copy_from_slice(b"dgn\0");
        d[20..22].copy_from_slice(&2428u16.to_le_bytes());
        d[24..26].copy_from_slice(&2427u16.to_le_bytes());
        assert!(tables::read(&[&d[..]; 9]).is_err());
    }

    #[test]
    #[ignore = "requires the private US export"]
    fn extra_rules_do_not_inherit_the_wrong_win_condition() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        Challenge::start(&mut f, 91);
        f.actors[1].life = 0;
        f.step(Default::default());
        assert_eq!(f.result, Some(0));
        let mut f = Fight::on_stage(&root, [2, 0], 20)?;
        f.training = true;
        f.practice_distance(1.25)?;
        f.training = false;
        Challenge::start(&mut f, 91);
        for tick in 0..140 {
            let kick = Pad { down: tick < 5, buttons: if tick < 5 { 4 } else { 0 }, ..Default::default() };
            f.step([Pad::default(), kick]);
            if f.result.is_some() {
                break;
            }
        }
        assert_eq!(f.result, Some(1));
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        Challenge::configure(&mut f, 75, 50 * 60, [LIFE, 2 * LIFE]);
        for _ in 0..25 {
            f.step(Default::default());
        }
        assert!(f.actors[0].life < LIFE);
        assert_eq!(f.actors[1].life, 2 * LIFE);
        Challenge::start(&mut f, 107);
        assert!(f.mission.unwrap().air_goal());
        Ok(())
    }

    #[test]
    #[ignore = "requires the private US export"]
    fn mission_tables_and_dungeon_paths() -> Result<()> {
        let book = Book::read(Path::new(&std::env::var_os("OK_SC2").unwrap()))?;
        let missions = &book.missions;
        assert_eq!(missions.len(), COUNT);
        assert_eq!(missions.iter().filter(|m| m.weapon_prize.is_some()).count(), 13);
        let mut profile = Progress::default();
        profile.restore_prizes(&book);
        assert!(!profile.owned(8, 4));
        for id in 0..=16 {
            profile.complete(id, 0, 0);
        }
        profile.restore_prizes(&book);
        profile.restore_prizes(&book);
        assert!(profile.owned(8, 4));
        assert!(profile.purchase(0, 8, 4));
        assert_eq!(profile.gold, 0);
        let first = &missions[1].encounter;
        assert_eq!((first.gold, first.xp), (900, 380));
        assert_eq!(first.battles.iter().map(|b| b.opponent(0, 0)).collect::<Vec<_>>(), [7, 8, 3]);
        assert_eq!(missions[3].encounter.battles[0].seconds, 20);
        assert_eq!(missions[11].encounter.battles[0].hp[0], LIFE / 2);
        assert_eq!(missions[PLACES + 2].encounter.battles.len(), 4);
        assert_eq!(missions[PLACES + 2].encounter.battles[3].opponent(0, 0), 23);
        assert!(missions[12].encounter.battles[1].add_time);
        let mut rooms = 0;
        let mut boards = 0;
        for m in missions {
            assert!(super::super::STAGES.contains(&m.encounter.stage));
            let Some(d) = &m.dungeon else { continue };
            boards += 1;
            let mut todo = vec![d.entry];
            let mut seen = [false; CELLS];
            while let Some(cell) = todo.pop() {
                if std::mem::replace(&mut seen[cell], true) {
                    continue;
                }
                rooms += 1;
                let encounter = d.rooms[cell].as_ref().unwrap();
                assert_eq!(encounter.battles.is_empty(), cell == d.entry);
                assert!(super::super::STAGES.contains(&encounter.stage));
                for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
                    if let Some(next) = d.neighbor(cell, dx, dy) {
                        assert_eq!(d.neighbor(next, -dx, -dy), Some(cell));
                        todo.push(next)
                    }
                }
            }
            assert!(seen[d.boss]);
            assert!(d.rooms.iter().zip(seen).all(|(r, s)| r.is_some() == s));
        }
        assert_eq!((boards, rooms), (20, 376));
        Ok(())
    }

    #[test]
    fn campaign_gates_shop_and_save_round_trip() {
        let mut p = Progress::default();
        assert!(!p.purchase(6, 0, 4));
        assert_eq!(p.complete(5, 500, 1600), (0, 0));
        for i in 0..39 {
            assert!(p.open(i));
            p.complete(i, 400, 600);
        }
        assert!([1, 5, 9, 12, 18].into_iter().all(|slot| p.unlocked(slot)));
        assert!(p.open(PLACES) && !p.open(40));
        assert!(p.purchase(6, 0, 4));
        let gold = p.gold;
        assert!(p.purchase(6, 0, 4));
        assert_eq!(p.gold, gold);
        let saved: Progress = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(saved.weapon(0), 4);
        p.xp = 71000;
        p.complete(12, 750, 3000);
        assert!(p.open(40));
        for _ in 0..3 {
            for i in 0..COUNT {
                p.complete(i, 400, 600);
            }
        }
        assert!((0..COUNT).all(|i| p.done(i)));
        assert!(p.unlocked(20));
    }
    #[test]
    #[ignore = "requires the private US export"]
    fn tutorial_requires_the_sequence_and_cannot_be_won_on_time() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut fight = Fight::on_stage(&root, [0, 2], 20)?;
        Challenge::start(&mut fight, 0);
        let mut timeout = fight.clone();
        timeout.time = LIMIT - 1;
        timeout.step(Default::default());
        assert_eq!(timeout.result, Some(1));
        for buttons in [1, 2, 4, 8, 9, 10] {
            fight.step([Pad { buttons, ..Default::default() }, Pad::default()]);
            fight.step(Default::default());
        }
        assert_eq!(fight.result, Some(0));
        Ok(())
    }
    #[test]
    #[ignore = "requires the private US export"]
    fn weapon_master_tables_and_gear() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let book = Book::read(&root)?;
        assert_eq!(book.map[16], "Proving Grounds");
        assert!(book.objectives.iter().all(|s| !s.is_empty()));
        assert_eq!(book.weapons.iter().map(Vec::len).sum::<usize>(), 228);
        for (id, items) in book.weapons.iter().enumerate() {
            for (item, _) in items.iter().enumerate() {
                let style = data::Style::equipped(&root, id, id, item).with_context(|| format!("style {id} weapon {item}"))?;
                assert_eq!(style.weapon, item);
            }
        }
        Ok(())
    }
}
