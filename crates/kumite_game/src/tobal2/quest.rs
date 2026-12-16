//! Native Tobal 2 progression. Catalog slots 0..9 are starters, 10..14
//! bosses and 15..199 correspond to Quest numbers 1..185. Acquiring data,
//! seeing an opponent and earning control are separate operations.
use super::fight::{HEALTH, PLAYABLE, QUEST_START, STARTERS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

// Arena IDs in 0x800c482c and 0x800c483c. Tournament increments its
// index before stage one and wraps after thirteen entries.
pub const STAGES: [usize; 15] = {
    let indices = [1, 4, 18, 5, 14, 10, 8, 11, 0, 3, 17, 15, 7, 16, 20];
    let mut ids = [0; 15];
    let mut i = 0;
    while i < ids.len() {
        ids[i] = ok_tobal2_converter::replay::ARENAS[indices[i]];
        i += 1;
    }
    ids
};

pub const fn monster(number: usize) -> usize {
    QUEST_START - 1 + number
}
pub const DUNGEONS: [&str; 8] = ["PRACTICE", "PYRAMID", "DESERT SHIP", "MINE 1", "MINI MINE", "MINE 2", "CASTLE", "FINAL CAVE"];
const DEPTH: [u8; 8] = [5, 8, 5, 5, 2, 7, 13, 38];
const PSYCHO: [usize; 10] = [170, 171, 172, 176, 175, 174, 173, 177, 178, 179];
pub const LEVELS: [&str; 3] = ["EASY", "NORMAL", "HARD"];
pub const CLOCK: [u8; 6] = [15, 30, 40, 60, 99, 0];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub controlled: BTreeSet<usize>,
    pub seen: BTreeSet<usize>,
    pub endings: [u16; 3],
    pub difficulty: usize,
    pub rounds: u8,
    pub clock: usize,
    pub mono: bool,
    pub recovery: u8,
    pub quest: Option<Quest>,
    pub replays: u32,
    pub watched: u32,
    pub demos: u32,
    pub monster_vs: bool,
    pub replay: Option<Replay>,
}
impl Default for Progress {
    fn default() -> Self {
        Self {
            controlled: BTreeSet::new(),
            seen: BTreeSet::new(),
            endings: [0; 3],
            difficulty: 1,
            rounds: 2,
            clock: 3,
            mono: false,
            recovery: 0,
            quest: None,
            replays: 0,
            watched: 0,
            demos: 0,
            monster_vs: false,
            replay: None,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Replay {
    #[serde(default = "first_arena")]
    pub arena: usize,
    pub slots: [usize; 2],
    pub costumes: [bool; 2],
    pub frames: Vec<u16>,
    pub limit: u32,
    pub health: [i32; 2],
}
fn first_arena() -> usize {
    632
}
impl Progress {
    pub fn sanitize(&mut self) {
        self.difficulty = self.difficulty.min(2);
        self.clock = self.clock.min(CLOCK.len() - 1);
        self.rounds = self.rounds.clamp(1, 5);
        self.recovery = self.recovery.min(5);
        self.controlled.retain(|id| (10..PLAYABLE).contains(id));
        self.seen.retain(|id| (QUEST_START..PLAYABLE).contains(id));
        if let Some(q) = &mut self.quest
            && !q.native_health
            && q.hp <= 100
        {
            q.hp = (i32::from(q.hp) * HEALTH / 100) as u16;
            q.native_health = true;
        }
        // Preserve health recorded by older VS tapes. Adapting it would
        // change their ending tick. Only new rounds use the larger gauge.
        if let Some(r) = &mut self.replay
            && !STAGES.contains(&r.arena)
        {
            r.arena = 632;
        }
        if self.quest.as_ref().is_some_and(|q| !q.valid()) {
            self.quest = None;
        }
        if self.replay.as_ref().is_some_and(|r| {
            r.health.iter().any(|hp| !(1..=HEALTH).contains(hp)) || r.limit > 99 * 60 || r.frames.is_empty() || r.frames.len() > 36000 || r.slots.iter().any(|&id| !self.available(id))
        }) {
            self.replay = None;
        }
    }
    pub fn available(&self, slot: usize) -> bool {
        slot < STARTERS.len() || (slot < PLAYABLE && self.controlled.contains(&slot))
    }
    // SLPM-86033 increments the save and playback bytes before comparing
    // against 0x65 at 0x8006f134 and 0x80070aa8. Both start at zero.
    pub fn save_replay(&mut self, replay: Replay) {
        self.monster_vs |= replay.slots.iter().any(|&id| id >= QUEST_START);
        self.replay = Some(replay);
        self.replays = self.replays.saturating_add(1);
        if self.replays >= 101 {
            self.controlled.insert(monster(157));
        }
    }
    pub fn play_replay(&mut self) {
        if self.replay.is_none() {
            return;
        }
        self.watched = self.watched.saturating_add(1);
        if self.watched >= 101 {
            self.controlled.insert(monster(158));
        }
    }
    pub fn finish_demo(&mut self) {
        // ALLBIN 1108 has 14 groups of length-prefixed replays.
        const TOTAL: u32 = 8 + 9 + 6 + 8 + 9 + 9 + 8 + 8 + 8 + 6 + 7 + 6 + 7 + 7;
        self.demos = self.demos.saturating_add(1);
        if self.demos >= TOTAL {
            self.controlled.insert(monster(136));
        }
    }
    pub fn clear_tournament(&mut self, slot: usize, continued: bool) {
        if !self.available(slot) {
            return;
        }
        let difficulty = self.difficulty.min(2);
        self.controlled.insert([10, 12, 11][difficulty]);
        if !continued {
            self.controlled.insert(monster([180, 14, 64][difficulty]));
        }
        if slot >= QUEST_START {
            self.controlled.insert(monster([140, 127, 21][difficulty]));
        }
        if slot < 10 {
            self.endings[difficulty] |= 1 << slot;
            if self.endings[difficulty] & 1023 == 1023 {
                self.controlled.insert(monster(28 + difficulty));
            }
        }
    }
    pub fn encounter(&mut self, slot: usize) {
        if (QUEST_START..PLAYABLE).contains(&slot) {
            self.seen.insert(slot);
        }
    }
    /// The purple stone must deliver the last hit to a living opponent.
    pub fn capture(&mut self, slot: usize, hp: i32, remaining: i32) -> bool {
        if remaining <= 0 || !(1..10).contains(&hp) {
            return false;
        }
        let Some(q) = &self.quest else { return false };
        if q.enemy() != Some(slot) || slot < QUEST_START {
            return false;
        }

        self.seen.insert(slot);
        self.controlled.insert(slot);
        self.victory(slot, remaining);
        true
    }
    /// Advance a cleared encounter once. Boss rewards require the last
    /// opponent of the encounter, including both phases in the Castle.
    pub fn victory(&mut self, slot: usize, remaining: i32) {
        let Some(q) = &mut self.quest else { return };
        if remaining <= 0 || q.enemy() != Some(slot) {
            return;
        }
        q.hp = remaining.clamp(1, HEALTH) as u16;
        if q.dungeon != 4 {
            q.experience = q.experience.saturating_add(1);
        }
        if !q.boss() {
            q.defeated |= 1 << q.cell;
            q.key = true;
            return;
        }
        if q.phase + 1 < q.boss_count() {
            q.phase += 1;
            return;
        }
        match q.dungeon {
            0 => {
                self.controlled.insert(monster(10));
            }
            1 => {
                self.controlled.insert(13);
            }
            2 => {
                self.controlled.insert(monster(1));
            }
            6 => {
                self.controlled.insert(14);
            }
            _ => {}
        }
        q.dungeon += 1;
        q.floor = 0;
        q.phase = 0;
        q.reset();
        if q.dungeon == 7 {
            q.experience = 0;
        }
        q.hp = HEALTH as u16;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Quest {
    pub hero: usize,
    pub dungeon: usize,
    pub floor: u8,
    pub phase: u8,
    pub cell: u8,
    pub stones: u8,
    pub hp: u16,
    #[serde(default)]
    native_health: bool,
    pub experience: u16,
    pub key: bool,
    pub seed: u32,
    pub defeated: u64,
}
#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub enum Tile {
    Open,
    Wall,
    Exit,
    Stone,
    Food,
    Enemy(usize),
}
pub const WIDTH: u8 = 9;
pub const HEIGHT: u8 = 7;
const EXIT: u8 = WIDTH * HEIGHT - 1;
impl Quest {
    pub fn new(hero: usize, seed: u32) -> Self {
        Self { hero, dungeon: 0, floor: 0, phase: 0, cell: 0, stones: 0, hp: HEALTH as u16, native_health: true, experience: 0, key: false, seed, defeated: 0 }
    }
    fn valid(&self) -> bool {
        self.hero < 10
            && self.dungeon <= DEPTH.len()
            && (self.finished() || (self.floor <= DEPTH[self.dungeon] && self.phase < self.boss_count()))
            && self.cell <= EXIT
            && (1..=HEALTH as u16).contains(&self.hp)
    }
    pub fn finished(&self) -> bool {
        self.dungeon == DUNGEONS.len()
    }
    pub fn boss(&self) -> bool {
        !self.finished() && self.floor == DEPTH[self.dungeon]
    }
    fn boss_count(&self) -> u8 {
        match self.dungeon {
            5 | 7 => 2,
            6 => 3,
            _ => 1,
        }
    }
    fn boss_slot(&self) -> usize {
        match self.dungeon {
            0 => monster(7),
            1 => 13,
            2 => monster(79),
            3 => monster(PSYCHO[self.hero]),
            5 => monster([56, 24][self.phase as usize]),
            6 => [monster(3), 13, 14][self.phase as usize],
            7 => monster(138 + self.phase as usize),
            _ => monster(46),
        }
    }
    fn reset(&mut self) {
        self.cell = 0;
        self.defeated = 0;
        self.key = false;
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
    }
    pub fn retry(&mut self) {
        self.floor = 0;
        self.phase = 0;
        self.stones = 0;
        self.hp = HEALTH as u16;
        self.reset();
    }
    pub fn enemy(&self) -> Option<usize> {
        if self.finished() {
            return None;
        }
        if self.boss() {
            return Some(self.boss_slot());
        }
        match self.tile(self.cell) {
            Tile::Enemy(slot) => Some(slot),
            _ => None,
        }
    }
    fn pool(&self) -> &'static [usize] {
        let region = if self.dungeon == 7 {
            match self.floor {
                0..=4 => 0,
                5..=11 => 1,
                12..=15 => 2,
                16..=20 => 3,
                21..=25 => 5,
                _ => 6,
            }
        } else {
            self.dungeon
        };
        // Quest list numbers, independent of the model index. Boss and
        // tournament rewards never enter the random encounter pool.
        match region {
            0 => &[4, 36, 40, 42, 44, 52, 53, 59, 66, 67, 68, 94, 95, 96, 97, 98, 99, 154, 160, 181, 182],
            1 => &[2, 22, 33, 34, 38, 60, 61, 62, 63, 65, 71, 72, 73, 74, 75, 105, 107, 108, 109, 118],
            2 => &[58, 77, 78, 80, 81, 82, 83, 84, 85, 86, 87, 88, 101, 128],
            3 | 4 => &[46, 76, 93, 102, 106, 114, 115, 116, 124, 125, 131, 132, 133, 134, 135, 152],
            5 => &[9, 13, 17, 18, 37, 39, 89, 90, 91, 92, 100, 104, 119, 120, 121, 122, 123, 126, 129, 130, 159],
            _ => &[8, 12, 15, 16, 26, 27, 31, 32, 43, 45, 47, 48, 49, 50, 51, 54, 55, 69, 103, 110, 111, 112, 113, 117, 150, 151, 161, 162, 163, 164, 165, 166, 167, 168, 169, 183, 185],
        }
    }
    pub fn tile(&self, cell: u8) -> Tile {
        if cell > EXIT {
            return Tile::Wall;
        }
        if cell == EXIT {
            return Tile::Exit;
        }
        if self.defeated & (1 << cell) != 0 || cell == 0 {
            return Tile::Open;
        }
        let x = cell % WIDTH;
        let y = cell / WIDTH;
        // Keep a route to the stairs on the upper and right edges.
        let roll = (self.seed ^ (cell as u32).wrapping_mul(0x9e3779b9)).rotate_left(9).wrapping_mul(0x85ebca6b);
        if cell == 1 {
            return Tile::Stone;
        }
        if cell == WIDTH * 5 + 8 {
            return Tile::Food;
        }
        if x > 0 && y > 0 && x < WIDTH - 1 && y < HEIGHT - 1 && roll % 7 < 2 {
            return Tile::Wall;
        }
        if cell == 4 || cell == WIDTH * 3 + 8 || roll % 17 < 3 {
            let pool = self.pool();
            return Tile::Enemy(monster(pool[(roll as usize / 17) % pool.len()]));
        }
        if roll % 19 == 3 {
            return Tile::Food;
        }
        if roll % 23 == 5 {
            return Tile::Stone;
        }
        Tile::Open
    }
    pub fn step(&mut self, dx: i8, dy: i8) {
        if self.finished() || self.enemy().is_some() {
            return;
        }
        let x = (self.cell % WIDTH) as i8 + dx;
        let y = (self.cell / WIDTH) as i8 + dy;
        if !(0..WIDTH as i8).contains(&x) || !(0..HEIGHT as i8).contains(&y) {
            return;
        }
        let cell = x as u8 + WIDTH * y as u8;
        match self.tile(cell) {
            Tile::Wall => return,
            Tile::Exit if self.key => {
                self.floor += 1;
                if self.dungeon == 4 && self.boss() {
                    self.dungeon += 1;
                    self.floor = 0;
                }
                self.reset();
                return;
            }
            Tile::Exit => return,
            Tile::Food => {
                self.hp = (self.hp + 30).min(HEALTH as u16);
                self.defeated |= 1 << cell;
            }
            Tile::Stone => {
                self.stones = self.stones.saturating_add(1);
                self.defeated |= 1 << cell;
            }
            _ => {}
        }
        self.cell = cell;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{Context, Result};
    #[test]
    fn tournament_does_not_unlock_quest_bosses() {
        let mut p = Progress::default();
        for rank in 0..3 {
            p.difficulty = rank;
            for slot in 0..10 {
                p.clear_tournament(slot, true)
            }
            assert!(p.available(monster(28 + rank)));
            assert!(!p.available(monster([180, 14, 64][rank])));
            p.clear_tournament(1, false);
            assert!(p.available(monster([180, 14, 64][rank])));
        }
        assert!(p.available(10) && p.available(11) && p.available(12));
        assert!(!p.available(13) && !p.available(14));
    }
    #[test]
    fn capture_requires_an_encounter_and_a_lethal_stone() -> Result<()> {
        let mut p = Progress { quest: Some(Quest::new(0, 12)), ..Progress::default() };
        let q = p.quest.as_mut().context("Quest")?;
        for _ in 0..4 {
            q.step(1, 0)
        }
        let enemy = q.enemy().context("enemy")?;
        p.encounter(enemy);
        assert!(!p.available(enemy));
        for hp in [0, 10, 100] {
            assert!(!p.capture(enemy, hp, 50));
        }
        assert!(!p.capture(enemy + 1, 1, 50));
        assert!(p.capture(enemy, 9, 50));
        assert!(!p.capture(enemy, 9, 50));
        assert!(p.available(enemy));
        Ok(())
    }
    #[test]
    fn complete_each_dungeon_and_resume_between_floors() -> Result<()> {
        let mut p = Progress { quest: Some(Quest::new(3, 2026)), ..Progress::default() };
        for _ in 0..4000 {
            let q = p.quest.as_mut().context("Quest")?;
            if q.finished() {
                break;
            }
            if let Some(enemy) = q.enemy() {
                p.victory(enemy, 100);
            } else if q.cell % WIDTH == WIDTH - 1 {
                q.step(0, 1)
            } else {
                q.step(1, 0)
            }
            let bytes = serde_json::to_vec(&p)?;
            p = serde_json::from_slice(&bytes)?;
            p.sanitize();
        }
        assert!(p.quest.context("Quest")?.finished());
        assert!(p.controlled.is_superset(&[13, 14, monster(1), monster(10)].into_iter().collect()));
        Ok(())
    }
}

#[test]
fn replay_unlocks_use_separate_post_increment_counters() {
    let mut p = Progress::default();
    let replay = Replay { arena: 632, slots: [0, 1], costumes: [false; 2], frames: vec![1], limit: 3600, health: [100; 2] };
    p.play_replay();
    assert_eq!(p.watched, 0);
    for _ in 0..100 {
        p.save_replay(replay.clone());
        p.play_replay();
    }
    for _ in 0..105 {
        p.finish_demo();
    }
    assert!(p.controlled.is_empty());
    p.save_replay(replay);
    assert!(p.available(monster(157)));
    assert!(!p.available(monster(158)));
    p.play_replay();
    assert!(p.available(monster(158)));
    p.finish_demo();
    assert!(p.available(monster(136)));
}

#[test]
fn old_quest_health_is_converted_once() {
    let mut q = Quest::new(0, 1);
    q.hp = 50;
    q.native_health = false;
    let mut p = Progress { quest: Some(q), ..Default::default() };
    for _ in 0..2 {
        p.sanitize();
        assert_eq!(p.quest.as_ref().map(|q| q.hp), Some(128));
    }
}
