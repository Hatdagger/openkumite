//! Selection belongs to the local session. Starting a round only changes
//! the fight, so advancing the tournament preserves outfit and opponent.
use crate::menu::Key;
use kumite_game::tobal2::fight::{Pick, STARTERS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    Select,
    Battle,
    Champion,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Exit,
    Preview,
    Load,
}
pub struct Menu {
    pub screen: Screen,
    pub versus: bool,
    pub picks: [Pick; 2],
    pub first: [usize; 2],
    pub locked: [bool; 2],
    pub round: usize,
}
impl Menu {
    pub fn new(versus: bool) -> Self {
        Self { screen: if versus { Screen::Select } else { Screen::Title }, versus, picks: [Pick::default(); 2], first: [0; 2], locked: [false; 2], round: 0 }
    }
    pub fn select(&mut self) {
        self.screen = Screen::Select;
        self.locked = [false; 2];
        self.first = self.picks.map(|p| p.slot.saturating_sub(3));
        self.round = 0;
    }
    fn load(&mut self) -> Action {
        if !self.versus {
            self.picks[1] = Pick::first((self.picks[0].slot + self.round + 1) % STARTERS.len());
        }
        self.screen = Screen::Battle;
        Action::Load
    }
    pub fn result(&mut self, winner: Option<usize>) -> Action {
        if self.versus {
            self.select();
            return Action::None;
        }
        if winner == Some(0) {
            self.round += 1;
            if self.round == STARTERS.len() - 1 {
                self.screen = Screen::Champion;
                return Action::None;
            }
        }
        self.load()
    }
    pub fn input(&mut self, side: usize, key: Key) -> Action {
        if side > 1 {
            return Action::None;
        }
        let confirm = matches!(key, Key::Start | Key::Button(0..=2));
        let back = matches!(key, Key::Back | Key::Button(3));
        match self.screen {
            Screen::Title => {
                if back {
                    return Action::Exit;
                }
                if matches!(key, Key::Up | Key::Down | Key::Left | Key::Right) {
                    self.versus = !self.versus
                }
                if confirm {
                    self.versus |= side == 1;
                    self.select()
                }
            }
            Screen::Select => {
                if side == 1 && !self.versus {
                    if matches!(key, Key::Start) {
                        self.versus = true;
                    }
                    return Action::None;
                }
                if back {
                    if self.locked[side] {
                        self.locked[side] = false
                    } else {
                        self.screen = Screen::Title;
                    }
                } else if !self.locked[side] {
                    let pick = &mut self.picks[side];
                    match key {
                        Key::Left | Key::Right => {
                            let n = STARTERS.len();
                            let delta = if key == Key::Left { n - 1 } else { 1 };
                            pick.slot = (pick.slot + delta) % n;
                            let first = &mut self.first[side];
                            if (pick.slot + n - *first) % n >= 4 {
                                *first = (*first + delta) % n;
                            }
                        }
                        Key::Up | Key::Down => pick.alternate = !pick.alternate,
                        _ if confirm => {
                            self.locked[side] = true;
                            if !self.versus || self.locked.iter().all(|v| *v) {
                                return self.load();
                            }
                            return Action::Preview;
                        }
                        _ => {}
                    }
                }
            }
            Screen::Champion => {
                if back || confirm {
                    *self = Self::new(false)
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
        assert!(m.versus);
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
        m.result(Some(0));
        assert_eq!(m.screen, Screen::Select);
        assert_eq!(m.locked, [false; 2]);
    }
    #[test]
    fn tournament_retries_then_visits_each_other_starter_once() {
        for slot in 0..STARTERS.len() {
            let mut m = Menu::new(false);
            m.input(0, Key::Start);
            m.picks[0].slot = slot;
            assert_eq!(m.input(0, Key::Button(0)), Action::Load);
            let first = m.picks;
            assert_eq!(m.result(Some(1)), Action::Load);
            assert_eq!(first, m.picks);
            let mut seen = vec![slot];
            for _ in 1..STARTERS.len() {
                let opponent = m.picks[1].slot;
                assert!(!seen.contains(&opponent));
                seen.push(opponent);
                m.result(Some(0));
            }
            assert_eq!(m.screen, Screen::Champion);
            m.input(0, Key::Start);
            assert_eq!(m.screen, Screen::Title);
        }
    }
}
