//! Rules which apply around a fight. Replay stores both players' actual
//! inputs, including neutral and held frames.
use super::menu::{Menu, Mode};
use kumite_game::tobal2::{
    fight::Fight,
    quest::{Replay, CLOCK},
};
use kumite_sim::input::Pad;

fn encode(p: Pad) -> u8 {
    (p.buttons & 15) << 4 | u8::from(p.left) | u8::from(p.right) << 1 | u8::from(p.up) << 2 | u8::from(p.down) << 3
}
fn decode(b: u8) -> Pad {
    Pad { buttons: b >> 4, left: b & 1 != 0, right: b & 2 != 0, up: b & 4 != 0, down: b & 8 != 0, start: false }
}
fn demo_pad(word: u16) -> Pad {
    use kumite_sim::input::console::*;
    let has = |bit: u16| u8::from(word & bit != 0);
    Pad {
        left: word & LEFT != 0,
        right: word & RIGHT != 0,
        up: word & UP != 0,
        down: word & DOWN != 0,
        buttons: has(SQUARE) | has(TRIANGLE) << 1 | has(CROSS) << 2 | has(R1) << 3 | has(L1) << 4,
        start: false,
    }
}
#[derive(Default)]
pub struct Round {
    tape: Vec<u16>,
    index: usize,
    held: bool,
    pub captured: bool,
    pub combo: u16,
    pub damage: i32,
    pub total: i32,
    last_hit: Option<u32>,
    pub input: Pad,
}
impl Round {
    pub fn start(&mut self, f: &mut Fight, m: &Menu) {
        *self = Self::default();
        let mut hp = m.starting_hp;
        f.limit = match m.mode {
            Mode::Replay => m.progress.replay.as_ref().map_or(0, |r| {
                hp = r.health;
                r.limit
            }),
            Mode::Quest => {
                f.quest = m.progress.quest.as_ref().filter(|q| q.dungeon != 4).map(|q| q.pack.clone());
                0
            }
            Mode::Training => 0,
            Mode::Demo => 3600,
            _ => u32::from(CLOCK[m.progress.clock]) * 60,
        };
        f.training = m.training();
        f.wins = m.wins;
        f.sets = if matches!(m.mode, Mode::Tournament | Mode::Vs) { m.progress.rounds } else { 0 };
        for (p, hp) in f.players.iter_mut().zip(hp) {
            p.hp = hp;
        }
    }
    pub fn step(&mut self, f: &mut Fight, m: &mut Menu, mut input: [Pad; 2]) {
        if f.ended != 0 {
            f.step([Pad::default(); 2]);
            return;
        }
        let difficulty = m.progress.difficulty;
        match m.mode {
            Mode::Tournament => input[1] = f.cpu_level(1, difficulty),
            Mode::Quest => {
                input[1] = f.cpu_level(1, difficulty);
                if let Some(q) = &mut m.progress.quest {
                    q.pack.other_ticks = q.pack.other_ticks.saturating_add(1);
                }
                // Guard + low throws the selected purple stone. It must
                // actually reach the target, and the target can guard.
                let throwing = input[0].buttons & 12 == 12;
                if throwing {
                    input[0].buttons = 0;
                    if !self.held
                        && let Some(q) = m.progress.quest.as_mut()
                        && q.stones() > 0
                        && f.throw_stone()
                    {
                        q.throw();
                        m.dirty = true;
                    }
                }
                self.held = throwing;
            }
            Mode::Training => {
                input[1] = match m.dummy {
                    0 => Pad::default(),
                    1 => Pad { buttons: 8, ..Pad::default() },
                    2 => f.cpu_level(1, difficulty),
                    _ => input[1],
                };
                self.input = input[0];
            }
            Mode::Vs => {
                if self.tape.len() <= 36000 {
                    self.tape.push(u16::from_le_bytes(input.map(encode)));
                }
            }
            Mode::Demo => {
                let Some(pair) = m.demo.get(self.index) else {
                    m.progress.finish_demo();
                    m.dirty = true;
                    m.leave();
                    return;
                };
                input = pair.map(demo_pad);
                self.index += 1;
            }
            Mode::Replay => {
                let Some(word) = m.progress.replay.as_ref().and_then(|r| r.frames.get(self.index)) else {
                    m.leave();
                    return;
                };
                input = word.to_le_bytes().map(decode);
                self.index += 1;
            }
        }
        let hits = f.hits[0];
        let stunned = f.players[1].stun > 0;
        let before = f.players.each_ref().map(|p| p.pos);
        f.step(input);
        if m.mode == Mode::Quest
            && let Some(field) = &m.adventure.field
        {
            let origin = glam::Vec2::from_array(m.adventure.anchor.map(|v| v as f32));
            for (actor, old) in f.players.iter_mut().zip(before) {
                let valid = |v: glam::Vec2| field.valid((origin + v).to_array().map(|x| x.round() as i32));
                if !valid(actor.pos) {
                    let x = glam::Vec2::new(actor.pos.x, old.y);
                    let z = glam::Vec2::new(old.x, actor.pos.y);
                    actor.pos = if valid(x) {
                        x
                    } else if valid(z) {
                        z
                    } else {
                        old
                    };
                }
            }
        }
        if m.training() && f.hits[0] != hits {
            let follow = stunned || self.last_hit.is_some_and(|at| f.ticks - at <= 14);
            self.damage = f.damage[0];
            self.total = if follow { self.total + self.damage } else { self.damage };
            self.combo = if follow { self.combo.saturating_add(1) } else { 1 };
            self.last_hit = Some(f.ticks);
        }
        if f.ended == 0 {
            return;
        }
        let p = &mut m.progress;
        match m.mode {
            Mode::Quest => {
                if let (Some(q), Some(stats)) = (&mut p.quest, &f.quest) {
                    q.pack.xp = stats.xp;
                }
                let enemy = m.picks[1].slot;
                if f.winner == Some(0) {
                    let hp = f.players[0].hp;
                    if let Some(before) = f.capture_hp {
                        self.captured = p.capture(enemy, before, hp);
                    }
                    if !self.captured {
                        p.victory(enemy, hp);
                    }
                } else if let Some(q) = p.quest.as_mut() {
                    q.retry();
                }
            }
            Mode::Vs if self.tape.len() <= 36000 => {
                p.save_replay(Replay {
                    arena: m.arena,
                    slots: m.picks.map(|a| a.slot),
                    costumes: m.picks.map(|a| a.alternate),
                    frames: std::mem::take(&mut self.tape),
                    limit: f.limit,
                    health: m.starting_hp,
                });
            }
            Mode::Demo => p.finish_demo(),
            _ => return,
        }
        m.dirty = true;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_preserves_all_fight_buttons_and_directions() {
        for word in u16::MIN..=u16::MAX {
            assert_eq!(word, u16::from_le_bytes(word.to_le_bytes().map(decode).map(encode)));
        }
    }
}

#[cfg(test)]
mod match_tests {
    use super::super::menu::{Action, Screen};
    use super::*;
    use crate::menu::Key;
    use anyhow::{Context, Result};
    use kumite_game::tobal2::fight::catalog;
    use std::path::PathBuf;
    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn original_demo_rotation_selects_both_outfits_and_all_stages() -> Result<()> {
        use kumite_game::tobal2::quest::STAGES;
        let root = PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("Tobal 2")?);
        let mut m = Menu::new(false);
        let mut arenas = std::collections::BTreeSet::new();
        let mut ticks = 0;
        for j in 0..106 {
            m.progress.demos = j;
            m.screen = Screen::Title;
            m.idle = 598;
            assert_eq!(m.attract(&root)?, Action::None);
            assert_eq!(m.attract(&root)?, Action::Load);
            assert_eq!(m.mode, Mode::Demo);
            let mut f = Fight::matchup(&root, m.picks)?;
            let mut r = Round::default();
            r.start(&mut f, &m);
            assert_eq!(f.players.each_ref().map(|p| p.hp), [256; 2]);
            ticks += m.demo.len();
            arenas.insert(m.arena);
            r.step(&mut f, &mut m, [Pad::default(); 2]);
            assert_eq!(r.index, 1);
            m.leave();
            assert_eq!(m.progress.demos, j);
        }
        assert_eq!(ticks, 156_656);
        assert_eq!(arenas, STAGES.into_iter().collect());
        Ok(())
    }
    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn save_and_play_back_a_round_without_new_inputs() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("Tobal 2")?);
        let mut m = Menu::new(true);
        m.roster = catalog(&root)?;
        m.input(0, Key::Start);
        m.input(1, Key::Right);
        assert_eq!(m.input(1, Key::Start), Action::Load);
        let mut r = Round::default();
        let mut f = Fight::matchup(&root, m.picks)?;
        r.start(&mut f, &m);
        for _ in 0..5000 {
            let input = [f.cpu(0), f.cpu(1)];
            r.step(&mut f, &mut m, input);
            if f.ended > 0 {
                break;
            }
        }
        assert_eq!(m.progress.replays, 1);
        assert_eq!(m.progress.watched, 0);
        let expected = (f.winner, f.hits, f.ticks, f.players.each_ref().map(|a| a.hp));
        let data = serde_json::to_vec(&m.progress)?;
        m.progress = serde_json::from_slice(&data)?;
        m.progress.sanitize();
        m.screen = Screen::Options;
        m.cursor = 1;
        assert_eq!(m.input(0, Key::Start), Action::Load);
        let mut f = Fight::matchup(&root, m.picks)?;
        r.start(&mut f, &m);
        for _ in 0..5000 {
            r.step(&mut f, &mut m, [Pad::default(); 2]);
        }
        assert_eq!((f.winner, f.hits, f.ticks, f.players.each_ref().map(|a| a.hp)), expected);
        assert_eq!(m.progress.watched, 1);
        assert_eq!(m.progress.replays, 1);
        Ok(())
    }
    #[test]
    #[ignore = "needs OK_TOBAL2_EXPORT"]
    fn quest_stone_flight_unlocks_only_the_defeated_target() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("OK_TOBAL2_EXPORT").context("Tobal 2")?);
        let mut m = Menu::new(false);
        m.roster = catalog(&root)?;
        m.adventure = super::super::menu::adventure::Adventure::open(&root);
        m.seed = 12;
        for k in [Key::Down, Key::Down, Key::Start, Key::Start, Key::Start] {
            m.input(0, k);
        }
        assert_eq!(m.screen, Screen::Explore);
        m.input(0, Key::Back);
        m.input(0, Key::Button(0));
        m.input(0, Key::Button(1));
        m.input(0, Key::Button(0));
        let locations = m.adventure.field.as_ref().context("field")?.sites.clone();
        for i in [1, 0] {
            m.progress.quest.as_mut().unwrap().pos = locations[i].at;
            m.input(0, Key::Button(0));
        }
        assert_eq!(m.screen, Screen::Battle);
        let slot = m.picks[1].slot;
        assert!(m.progress.seen.contains(&slot));
        assert!(!m.progress.available(slot));
        let mut f = Fight::matchup(&root, m.picks)?;
        let mut r = Round::default();
        r.start(&mut f, &m);
        let stones = m.progress.quest.as_ref().context("Quest")?.stones();
        assert!(stones > 0);
        f.players[1].hp = 9;
        for _ in 0..48 {
            r.step(&mut f, &mut m, [Pad { buttons: 12, ..Pad::default() }, Pad::default()]);
        }
        assert!(r.captured);
        assert_eq!(f.winner, Some(0));
        assert_eq!(m.progress.controlled.len(), 1);
        assert!(m.progress.available(slot));
        assert_eq!(m.progress.quest.as_ref().context("Quest")?.stones(), stones - 1);
        m.result(f.winner, [100, 0]);
        assert_eq!(m.screen, Screen::Explore);
        m.unlock_all = false;
        assert_eq!(m.choices().len(), 10);
        m.input(0, Key::Back);
        m.input(0, Key::Back);
        assert_eq!(m.choices().len(), 11);
        Ok(())
    }
}
