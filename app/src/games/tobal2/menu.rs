//! Menus, round transitions and native progress. The catalog describes
//! installed data. Only the save determines which entries players can pick.
use crate::menu::Key;
use kumite_game::tobal2::{
    fight::{Character, Pick, HEALTH, PLAYABLE, QUEST_START, STARTERS},
    quest::{Progress, Quest, CLOCK, STAGES},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    Select,
    Battle,
    Champion,
    Options,
    Setup,
    Quest,
    Replace,
    Explore,
    Collection,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Exit,
    Preview,
    Load,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Tournament,
    Vs,
    Quest,
    Training,
    Replay,
    Demo,
}
pub const TITLES: [&str; 5] = ["TOURNAMENT", "VS", "QUEST", "TRAINING", "OPTIONS"];
pub const DUMMIES: [&str; 4] = ["STAND", "GUARD", "CPU", "PLAYER 2"];
// The SLPM-86033 tournament table uses disc IDs. HOM and OLIEMS
// trade places in selection order, and NORK precedes UDAN.
const LADDER: [usize; 13] = [1, 0, 2, 3, 4, 5, 6, 8, 9, 7, 10, 12, 11];
pub struct Menu {
    pub arena: usize,
    pub demo: Vec<[u16; 2]>,
    recent: std::collections::VecDeque<usize>,
    pub screen: Screen,
    pub mode: Mode,
    pub title: usize,
    pub cursor: usize,
    pub picks: [Pick; 2],
    pub first: [usize; 2],
    pub locked: [bool; 2],
    pub round: usize,
    pub wins: [u8; 2],
    pub starting_hp: [i32; 2],
    pub continued: bool,
    pub progress: Progress,
    pub roster: Vec<Character>,
    pub dummy: usize,
    pub seed: u32,
    pub dirty: bool,
    pub idle: u32,
}
fn shift(index: usize, back: bool, len: usize) -> usize {
    (index + if back { len - 1 } else { 1 }) % len
}
impl Menu {
    pub fn new(versus: bool) -> Self {
        Self {
            arena: 632,
            demo: Vec::new(),
            recent: Default::default(),
            screen: if versus { Screen::Select } else { Screen::Title },
            mode: if versus { Mode::Vs } else { Mode::Tournament },
            title: usize::from(versus),
            cursor: 0,
            picks: [Pick::default(); 2],
            first: [0; 2],
            locked: [false; 2],
            round: 0,
            wins: [0; 2],
            starting_hp: [HEALTH; 2],
            continued: false,
            progress: Progress::default(),
            roster: Vec::new(),
            dummy: 0,
            seed: 1,
            dirty: false,
            idle: 0,
        }
    }
    pub fn versus(&self) -> bool {
        self.mode == Mode::Vs
    }
    pub fn training(&self) -> bool {
        self.mode == Mode::Training
    }
    pub fn name(&self, slot: usize) -> &str {
        self.roster.get(slot).map(|c| c.name.as_str()).or_else(|| STARTERS.get(slot).map(|c| c.name)).unwrap_or("?")
    }
    pub fn full(&self) -> bool {
        self.roster.len() == PLAYABLE
    }
    pub fn choices(&self) -> Vec<usize> {
        (0..if self.mode == Mode::Quest { STARTERS.len() } else { self.roster.len().max(STARTERS.len()) }).filter(|&i| self.progress.available(i)).collect()
    }
    fn home(&mut self) {
        self.screen = Screen::Title;
        self.mode = Mode::Tournament;
        self.cursor = 0;
        self.idle = 0;
        self.picks = [Pick::default(); 2];
    }
    fn page(&mut self, screen: Screen, cursor: usize) {
        self.screen = screen;
        self.cursor = cursor;
    }
    fn reset_score(&mut self) {
        self.wins = [0; 2];
        self.starting_hp = [HEALTH; 2];
    }
    pub fn select(&mut self) {
        self.screen = Screen::Select;
        self.locked = [false; 2];
        self.reset_score();
        self.continued = false;
        self.round = 0;
        let choices = self.choices();
        for (i, p) in self.picks.iter_mut().enumerate() {
            if let Some(index) = choices.iter().position(|slot| *slot == p.slot) {
                self.first[i] = index.saturating_sub(3);
            } else {
                *p = Pick::default();
                self.first[i] = 0;
            }
        }
    }
    fn versus_arena(&mut self) {
        // Like the PS1, try three candidates to avoid recent arenas.
        let mut seed = self.seed;
        for _ in 0..3 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            self.arena = STAGES[((seed >> 16) * 15 / 65536) as usize];
            if !self.recent.contains(&self.arena) {
                break;
            }
        }
        self.recent.push_back(self.arena);
        if self.recent.len() > 11 {
            self.recent.pop_front();
        }
    }
    fn battle(&mut self) -> Action {
        match self.mode {
            Mode::Tournament => self.arena = STAGES[(self.round + 1) % 13],
            Mode::Training => self.arena = 635,
            Mode::Quest => self.arena = 632,
            Mode::Replay => self.arena = self.progress.replay.as_ref().map_or(632, |r| r.arena),
            _ => {}
        }
        self.screen = Screen::Battle;
        Action::Load
    }
    fn tournament(&mut self) -> Action {
        let slot = LADDER[self.round];
        self.picks[1] = Pick { slot, alternate: self.picks[0].slot == slot && !self.picks[0].alternate };
        self.battle()
    }
    pub fn explore(&mut self) -> Action {
        self.screen = Screen::Explore;
        self.dirty = true;
        if let Some(q) = &self.progress.quest
            && let Some(slot) = q.enemy()
        {
            self.picks = [Pick::first(q.hero), Pick::first(slot)];
            self.starting_hp = [i32::from(q.hp), HEALTH];
            self.progress.encounter(slot);
            return self.battle();
        }
        Action::None
    }
    pub fn leave(&mut self) {
        match self.mode {
            Mode::Quest => self.page(Screen::Quest, 1),
            Mode::Replay => self.page(Screen::Options, 1),
            Mode::Demo => self.home(),
            _ => self.select(),
        }
    }
    pub fn result(&mut self, winner: Option<usize>, hp: [i32; 2]) -> Action {
        match self.mode {
            Mode::Replay | Mode::Demo => {
                self.leave();
                return Action::None;
            }
            Mode::Training => return self.battle(),
            Mode::Quest => return self.explore(),
            _ => {}
        }
        let Some(i) = winner else { return self.battle() };
        self.wins[i] += 1;
        if self.wins[i] < self.progress.rounds {
            let recovery = i32::from(self.progress.recovery) * HEALTH / 10;
            if recovery > 0 {
                self.starting_hp[i] = (hp[i] + recovery).clamp(1, HEALTH);
                self.starting_hp[1 - i] = HEALTH;
            }
            return self.battle();
        }
        self.reset_score();
        if self.versus() {
            self.select();
            return Action::None;
        }
        if i == 0 {
            self.round += 1;
            if self.round == if self.full() { LADDER.len() } else { STARTERS.len() } {
                self.screen = Screen::Champion;
                if self.full() {
                    self.progress.clear_tournament(self.picks[0].slot, self.continued);
                    self.dirty = true;
                }
                return Action::None;
            }
        } else {
            self.continued = true;
        }
        self.tournament()
    }
    fn choose(&mut self, side: usize, key: Key, confirm: bool, back: bool) -> Action {
        if side == 1 && !self.versus() {
            if self.mode == Mode::Tournament && key == Key::Start {
                self.mode = Mode::Vs;
                self.title = 1;
            }
            return Action::None;
        }
        let side = if self.training() && self.locked[0] { 1 } else { side };
        if back {
            if self.locked[side] {
                self.locked[side] = false
            } else if self.training() && side == 1 {
                self.locked[0] = false;
            } else if self.mode == Mode::Quest {
                self.page(Screen::Quest, 0)
            } else {
                self.home()
            }
        } else if !self.locked[side] {
            let choices = self.choices();
            let pick = &mut self.picks[side];
            match key {
                Key::Left | Key::Right => {
                    let n = choices.len();
                    let at = choices.iter().position(|&s| s == pick.slot).unwrap_or(0);
                    let left = key == Key::Left;
                    let next = shift(at, left, n);
                    pick.slot = choices[next];
                    let first = &mut self.first[side];
                    if (next + n - *first) % n >= 4 {
                        *first = shift(*first, left, n);
                    }
                    if self.roster.get(pick.slot).is_some_and(|c| c.models[0] == c.models[1]) {
                        pick.alternate = false;
                    }
                }
                Key::Up | Key::Down => {
                    if self.roster.get(pick.slot).is_none_or(|c| c.models[0] != c.models[1]) {
                        pick.alternate = !pick.alternate;
                    }
                }
                _ if confirm => {
                    self.locked[side] = true;
                    match self.mode {
                        Mode::Tournament => return self.tournament(),
                        Mode::Quest => {
                            self.progress.quest = Some(Quest::new(self.picks[0].slot, self.seed));
                            return self.explore();
                        }
                        _ if self.locked.iter().all(|v| *v) => {
                            if self.versus() {
                                self.versus_arena();
                            }
                            return self.battle();
                        }
                        _ => return Action::Preview,
                    }
                }
                _ => {}
            }
        }
        Action::None
    }
    pub fn attract(&mut self, root: &std::path::Path) -> anyhow::Result<Action> {
        if self.screen != Screen::Title {
            return Ok(Action::None);
        }
        self.idle += 1;
        if self.idle < 600 {
            return Ok(Action::None);
        }
        self.idle = 0;
        let path = root.join(ok_tobal2_converter::replay::FILE);
        if !kumite_fs::exists(&path) {
            return Ok(Action::None);
        }
        let data = kumite_fs::read(&path)?;
        let demos = ok_tobal2_converter::replay::read(&data)?;
        let demo = demos[self.progress.demos as usize % demos.len()];
        self.demo = demo.pads()?;
        self.mode = Mode::Demo;
        self.picks = std::array::from_fn(|i| Pick { slot: demo.slots[i], alternate: demo.alternate[i] });
        self.arena = demo.arena;
        self.reset_score();
        Ok(self.battle())
    }
    pub fn input(&mut self, side: usize, key: Key) -> Action {
        self.idle = 0;
        if side > 1 {
            return Action::None;
        }
        let confirm = matches!(key, Key::Start | Key::Button(0..=2));
        let back = matches!(key, Key::Back | Key::Button(3));
        let prev = matches!(key, Key::Up | Key::Left);
        let vertical = matches!(key, Key::Up | Key::Down);
        let horizontal = matches!(key, Key::Left | Key::Right);
        match self.screen {
            Screen::Title => {
                if back {
                    return Action::Exit;
                }
                if vertical || horizontal {
                    self.title = shift(self.title, prev, TITLES.len());
                }
                if confirm {
                    if side == 1 {
                        self.title = 1;
                    }
                    match self.title {
                        2 => {
                            self.mode = Mode::Quest;
                            self.page(Screen::Quest, usize::from(self.progress.quest.is_some()));
                        }
                        4 => self.page(Screen::Options, 0),
                        _ => {
                            self.mode = [Mode::Tournament, Mode::Vs, Mode::Quest, Mode::Training][self.title];
                            self.select();
                        }
                    }
                }
            }
            Screen::Select => return self.choose(side, key, confirm, back),
            Screen::Champion => {
                if confirm || back {
                    self.home()
                }
            }
            Screen::Quest => {
                if back {
                    self.home();
                } else if vertical {
                    self.cursor = shift(self.cursor, prev, 3);
                } else if confirm {
                    match self.cursor {
                        0 if self.full() && self.progress.quest.is_some() => self.page(Screen::Replace, 1),
                        0 if self.full() => self.select(),
                        1 if self.full() && self.progress.quest.is_some() => return self.explore(),
                        2 => self.home(),
                        _ => {}
                    }
                }
            }
            Screen::Replace => {
                if back {
                    self.page(Screen::Quest, 1);
                } else if vertical || horizontal {
                    self.cursor ^= 1;
                } else if confirm {
                    if self.cursor == 0 {
                        self.select()
                    } else {
                        self.page(Screen::Quest, 1)
                    }
                }
            }
            Screen::Explore => {
                if back {
                    self.page(Screen::Quest, 1);
                } else if let Some(q) = self.progress.quest.as_mut() {
                    if q.finished() {
                        if confirm {
                            self.home();
                        }
                    } else if vertical || horizontal {
                        let n = if prev { -1 } else { 1 };
                        if vertical {
                            q.step(0, n)
                        } else {
                            q.step(n, 0)
                        }
                        return self.explore();
                    }
                }
            }
            Screen::Options => {
                if back {
                    self.home();
                } else if vertical {
                    self.cursor = shift(self.cursor, prev, 5);
                } else if confirm {
                    match self.cursor {
                        0 => self.page(Screen::Setup, 0),
                        1 => {
                            if let Some(r) = &self.progress.replay
                                && r.slots.iter().all(|&id| id < self.roster.len())
                            {
                                self.picks = std::array::from_fn(|i| Pick { slot: r.slots[i], alternate: r.costumes[i] });
                                self.progress.play_replay();
                                self.dirty = true;
                                self.mode = Mode::Replay;
                                return self.battle();
                            }
                        }
                        2 => self.page(Screen::Collection, 0),
                        3 => self.dummy = shift(self.dummy, false, DUMMIES.len()),
                        _ => self.home(),
                    }
                } else if horizontal && self.cursor == 3 {
                    self.dummy = shift(self.dummy, prev, DUMMIES.len());
                }
            }
            Screen::Collection => {
                if back || confirm {
                    self.page(Screen::Options, 2);
                } else if vertical || horizontal {
                    let count = PLAYABLE - QUEST_START;
                    let offset = if horizontal { 10 } else { 1 };
                    self.cursor = (self.cursor + if prev { count - offset } else { offset }) % count;
                }
            }
            Screen::Setup => {
                if back || (confirm && self.cursor == 5) {
                    self.page(Screen::Options, 0);
                } else if vertical {
                    self.cursor = shift(self.cursor, prev, 6);
                } else if horizontal || confirm {
                    let p = &mut self.progress;
                    match self.cursor {
                        0 => p.difficulty = shift(p.difficulty, prev, 3),
                        1 => p.rounds = 1 + shift(usize::from(p.rounds - 1), prev, 5) as u8,
                        2 => p.clock = shift(p.clock, prev, CLOCK.len()),
                        3 => p.recovery = shift(p.recovery as usize, prev, 6) as u8,
                        4 => p.mono = !p.mono,
                        _ => {}
                    }
                    self.dirty = true;
                }
            }
            Screen::Battle => {}
        }
        Action::None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portraits_scroll_in_both_directions_across_the_wrap() {
        let mut m = Menu::new(true);
        for key in [Key::Right, Key::Left] {
            for _ in 0..2 * STARTERS.len() {
                m.input(0, key);
                let col = (m.picks[0].slot + STARTERS.len() - m.first[0]) % STARTERS.len();
                assert!(col < 4);
                assert_eq!(m.first[1], 0);
            }
        }
        assert_eq!(m.picks[0].slot, 0);
        assert_eq!(m.first[0], 0);
    }
    #[test]
    fn two_players_choose_and_confirm_independently() {
        let mut m = Menu::new(false);
        m.input(0, Key::Down);
        m.input(0, Key::Start);
        assert!(m.versus());
        m.input(1, Key::Left);
        m.input(1, Key::Up);
        m.input(0, Key::Right);
        assert_eq!(m.input(1, Key::Button(0)), Action::Preview);
        m.input(1, Key::Right);
        assert_eq!(m.picks[1].slot, 9);
        m.input(1, Key::Back);
        assert!(!m.locked[1]);
        m.input(1, Key::Start);
        assert_eq!(m.input(0, Key::Start), Action::Load);
        assert_eq!(m.picks.map(|p| STARTERS[p.slot].models[usize::from(p.alternate)]), [19, 82]);
        m.progress.rounds = 1;
        m.result(Some(0), [100, 0]);
        assert_eq!(m.screen, Screen::Select);
        assert_eq!(m.locked, [false; 2]);
    }
    #[test]
    fn tournament_retries_then_faces_the_bosses() {
        let mut m = Menu::new(false);
        m.roster = (0..PLAYABLE).map(|_| Character { name: String::new(), models: [0, 1], bank: 0 }).collect();
        m.input(0, Key::Start);
        assert_eq!(m.input(0, Key::Button(0)), Action::Load);
        for _ in 0..2 {
            assert_eq!(m.result(Some(1), [0, 100]), Action::Load);
        }
        assert!(m.continued);
        for slot in LADDER {
            assert_eq!(m.picks[1].slot, slot);
            m.result(Some(0), [10, 0]);
            assert_eq!(m.wins, [1, 0]);
            m.result(Some(0), [10, 0]);
        }
        assert_eq!(m.screen, Screen::Champion);
        assert!(m.progress.available(12));
        assert!(!m.progress.available(28));
        m.input(0, Key::Start);
        m.input(0, Key::Start);
        m.input(0, Key::Left);
        assert_eq!(m.picks[0].slot, 12);
    }
    #[test]
    fn training_uses_one_pad_for_both_picks() {
        let mut m = Menu::new(false);
        for k in [Key::Up, Key::Up, Key::Start, Key::Right, Key::Start, Key::Right, Key::Right] {
            m.input(0, k);
        }
        assert!(m.training());
        assert_eq!(m.input(0, Key::Start), Action::Load);
        assert_eq!(m.picks.map(|p| p.slot), [1, 2]);
    }
}
