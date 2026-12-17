use super::{Game, Key, Screen, Series, STAGES};
use anyhow::Result;
use kumite_game::soulcalibur2::{
    master::{self, Book, Progress, COUNT},
    LIFE,
};
use std::path::Path;

pub(super) struct Campaign {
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
        let profile = crate::save::load_weapon_master();
        let index = (0..COUNT).find(|&id| profile.open(id) && !profile.done(id)).unwrap_or_default();
        Ok(Self { book: Book::read(root)?, profile, index, shop: false, item: 0, message: String::new(), wave: 0, life: LIFE })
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
        if c.shop {
            match key {
                Key::Up | Key::Left => c.item = (c.item + 11) % 12,
                Key::Down | Key::Right => c.item = (c.item + 1) % 12,
                Key::Button(3) | Key::Back => c.shop = false,
                Key::Start | Key::Button(1 | 2) => {
                    if c.profile.purchase(hero, c.item) {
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
                    c.wave = 0;
                    c.life = LIFE;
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
        let foe = master::opponent(c.index, c.wave, self.picks[0]);
        self.stage = match c.index % master::PLACES {
            28 => STAGES.iter().position(|&s| s == 20).unwrap_or(0),
            23 if c.index >= master::PLACES => STAGES.iter().position(|&s| s == 20).unwrap_or(0),
            6 | 48 => STAGES.iter().position(|&s| s == 398).unwrap_or(0),
            38 => STAGES.iter().position(|&s| s == 160).unwrap_or(0),
            _ => (c.index + c.wave) % STAGES.len(),
        };
        self.series = Series::default();
        self.pick(1, foe);
    }
    pub(super) fn mission_result(&mut self, won: bool, life: i32) -> bool {
        let c = &mut self.campaign;
        if won && c.wave + 1 < master::waves(c.index) {
            c.life = if c.index == 94 { life } else { (life + 30).min(LIFE) };
            c.wave += 1;
            self.mission_opponent();
            return true;
        }
        if won {
            let (xp, gold) = c.profile.complete(c.index);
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
        self.leave();
        self.name = self.announcer.mission(won);
        self.screen = Screen::Master;
        false
    }
}
