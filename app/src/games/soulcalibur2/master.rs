use super::{Game, Key, Screen, Series, STAGES};
use anyhow::Result;
use kumite_game::soulcalibur2::{
    master::{self, Book, Progress, COUNT},
    Fight, LIFE,
};
use std::path::Path;

pub(super) struct Run {
    pub cursor: usize,
    pub position: usize,
    pub visited: u64,
    pub gold: u32,
    pub xp: u32,
}
pub(super) struct Campaign {
    pub run: Option<Run>,
    remaining: usize,
    pub book: Book,
    pub profile: Progress,
    pub index: usize,
    pub shop: bool,
    pub item: usize,
    pub message: String,
    pub wave: usize,
    pub life: i32,
}
impl Campaign {
    pub fn new(root: &Path) -> Result<Self> {
        let book = Book::read(root)?;
        let mut profile = crate::save::load_weapon_master();
        profile.restore_prizes(&book);
        let index = (0..COUNT).find(|&id| profile.open(id) && !profile.done(id)).unwrap_or_default();
        Ok(Self { book, run: None, remaining: 0, profile, index, shop: false, item: 0, message: String::new(), wave: 0, life: LIFE })
    }
    pub fn encounter(&self) -> &master::Encounter {
        let mission = &self.book.missions[self.index];
        if let (Some(d), Some(run)) = (&mission.dungeon, &self.run)
            && let Some(room) = &d.rooms[run.cursor]
            && !room.battles.is_empty()
        {
            return room;
        }
        &mission.encounter
    }

    pub fn configure(&self, fight: &mut Fight, auto_cpu: bool) {
        let b = self.encounter().battles[self.wave];
        let life = if self.wave == 0 && self.run.is_none() && b.hp[0] > 0 { b.hp[0] } else { self.life };
        let hp = [life, if b.hp[1] > 0 { b.hp[1] } else { LIFE }];
        let frames = b.seconds * 60 + if b.add_time { self.remaining } else { 0 };
        if auto_cpu {
            fight.cpu_profile(b.difficulty);
        }
        master::Challenge::configure(fight, self.index, frames, hp);
    }

    pub(super) fn begin(&mut self) {
        self.wave = 0;
        self.life = LIFE;
        self.remaining = 0;
        self.run = self.book.missions[self.index].dungeon.as_ref().map(|d| Run { position: d.entry, cursor: d.entry, visited: 1 << d.entry, gold: 0, xp: 0 });
    }

    fn navigate(&mut self, key: Key) -> bool {
        let Some(run) = self.run.as_mut() else { return false };
        let Some(d) = &self.book.missions[self.index].dungeon else { return false };
        let (dx, dy) = match key {
            Key::Up => (0, -1),
            Key::Down => (0, 1),
            Key::Left => (-1, 0),
            Key::Right => (1, 0),
            Key::Back | Key::Button(3) => {
                self.run = None;
                self.message = "LEFT DUNGEON".into();
                return false;
            }
            Key::Button(1 | 2) | Key::Start => return run.cursor != run.position,
            _ => return false,
        };
        if let Some(next) = d.neighbor(run.position, dx, dy) {
            run.cursor = next;
            if run.visited & (1 << next) != 0 {
                run.position = next;
            }
        } else {
            run.cursor = run.position;
        }
        false
    }
    pub fn scroll(&mut self, forward: bool) {
        for _ in 0..COUNT {
            self.index = (self.index + if forward { 1 } else { COUNT - 1 }) % COUNT;
            if self.profile.open(self.index) {
                break;
            }
        }
    }
}
impl Game {
    pub(super) fn master_menu(&mut self, key: Key) -> bool {
        let hero = self.picks[0];
        let c = &mut self.campaign;
        c.message.clear();
        if c.run.is_some() {
            if c.navigate(key) {
                self.mission_opponent();
                return true;
            }
        } else if c.shop {
            match key {
                Key::Up | Key::Left => c.item = (c.item + 11) % 12,
                Key::Down | Key::Right => c.item = (c.item + 1) % 12,
                Key::Button(3) | Key::Back => c.shop = false,
                Key::Start | Key::Button(1 | 2) => {
                    if !c.profile.owned(hero, c.item) && master::offer(c.index, hero, c.item).is_none() {
                        c.message = "NOT SOLD IN THIS CHAPTER".into();
                    } else if c.profile.purchase(c.index, hero, c.item) {
                        crate::save::save_weapon_master(&c.profile);
                        c.message = "EQUIPPED".into();
                    } else {
                        c.message = "NOT ENOUGH GOLD".into();
                    }
                }
                _ => {}
            }
        } else {
            match key {
                Key::Button(3) | Key::Back => {
                    self.ready = [false; 2];
                    self.roster();
                }
                Key::Left | Key::Up => c.scroll(false),
                Key::Right | Key::Down => c.scroll(true),
                Key::Button(0) => {
                    if c.book.weapons[hero].len() == 12 {
                        c.item = c.profile.weapon(hero);
                        c.shop = true;
                    } else {
                        c.message = "THIS FIGHTER USES A FIXED OR BORROWED WEAPON".into();
                    }
                }
                Key::Start | Key::Button(1 | 2) => {
                    c.begin();
                    if c.run.is_some() {
                        return false;
                    }
                    self.mission_opponent();
                    return true;
                }
                _ => {}
            }
        }
        false
    }
    pub(super) fn mission_opponent(&mut self) {
        let c = &self.campaign;
        let battle = c.encounter().battles[c.wave];
        let mut foe = battle.opponent(self.picks[0], c.index * 7 + c.wave * 5 + c.run.as_ref().map_or(0, |r| r.cursor));
        // These locations constrain a random slot to an unlock opponent.
        if c.index == 6 {
            foe = 18;
        }
        if c.index == 45 + master::PLACES && c.wave + 1 == c.encounter().battles.len() {
            foe = 21;
        }
        let stage = c.encounter().stage;
        self.stage = STAGES.iter().position(|&s| s == stage).unwrap_or_default();
        self.series = Series::default();
        self.pick(1, foe);
    }
    pub(super) fn mission_result(&mut self, won: bool, life: i32, remaining: usize) -> bool {
        let c = &mut self.campaign;
        c.remaining = remaining;
        if won && c.wave + 1 < c.encounter().battles.len() {
            c.wave += 1;
            let battle = c.encounter().battles[c.wave];
            c.life = if battle.hp[0] > 0 { battle.hp[0] } else { (life + battle.recovery).min(LIFE) };
            self.mission_opponent();
            return true;
        }
        if won {
            let (mut xp, mut gold) = (c.encounter().xp, c.encounter().gold);
            if let (Some(run), Some(d)) = (&mut c.run, &c.book.missions[c.index].dungeon) {
                run.position = run.cursor;
                run.visited |= 1 << run.position;
                run.gold += gold;
                run.xp += xp;
                if run.position != d.boss {
                    c.life = life;
                    c.wave = 0;
                    c.message = format!("ROOM CLEAR     +{xp} EXP     +{gold} GOLD");
                    self.leave();
                    self.screen = Screen::Master;
                    return false;
                }
                xp = run.xp;
                gold = run.gold;
            } else if matches!(c.index % master::PLACES, 18 | 50 | 53) {
                gold *= 1 << c.wave;
            }
            let (xp, gold) = c.profile.complete(c.index, xp, gold);
            c.profile.restore_prizes(&c.book);
            crate::save::save_weapon_master(&c.profile);
            c.message = format!("MISSION CLEAR     +{xp} EXP     +{gold} GOLD");
            let index = c.index;
            for _ in 0..COUNT {
                c.scroll(true);
                if !c.profile.done(c.index) || index == c.index {
                    break;
                }
            }
        } else {
            c.message = "MISSION FAILED     ·     RETRY".into();
        }
        c.run = None;
        c.wave = 0;
        self.leave();
        self.name = self.announcer.mission(won);
        self.screen = Screen::Master;
        false
    }
}
