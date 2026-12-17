//! Rules for local ladders and elimination teams. The bout owns rounds
//! and damage, while this module decides who enters the next bout.
use super::LIFE;
use ok_soulcalibur2_converter::FIGHTER_IDS;

// US character IDs, independent of language or menu order. The four
// additional fighters have no standard Arcade route.
const INFERNO: u8 = 19;
fn rival(id: u8) -> Option<u8> {
    Some(match id {
        1 => 3,
        2 => 26,
        3 => 1,
        4 => 18,
        5 => 15,
        6 => 23,
        11 => 20,
        12 => 13,
        13 => 12,
        15 => 5,
        17 => 21,
        18 => 4,
        20 => 11,
        21 => 17,
        22 => 26,
        23 => 24,
        24 => 23,
        25 => 22,
        26 => 22,
        28 => 21,
        _ => return None,
    })
}
/// The six preliminary opponents are a deterministic rotation. Reserve
/// the story opponent and Inferno for the last two fights.
pub fn arcade_opponent(hero: usize, cleared: u32) -> Option<usize> {
    let id = *FIGHTER_IDS.get(hero)?;
    let boss = rival(id);
    let forced = match cleared {
        6 => boss,
        7 => Some(INFERNO),
        _ => None,
    };
    if let Some(target) = forced {
        return FIGHTER_IDS.iter().position(|&other| other == target);
    }
    let n = FIGHTER_IDS.len();
    (1..n)
        .map(|i| (hero + i) % n)
        .filter(|&i| {
            let other = FIGHTER_IDS[i];
            other != INFERNO && other < 30 && Some(other) != boss
        })
        .nth(cleared as usize)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Arcade,
    Versus,
    TimeAttack,
    Survival,
    Team,
    VersusTeam,
    Practice,
    WeaponMaster,
    Watch,
}
impl Mode {
    pub const ALL: [Self; 9] = [Self::Arcade, Self::Versus, Self::TimeAttack, Self::Survival, Self::Team, Self::VersusTeam, Self::Practice, Self::WeaponMaster, Self::Watch];
    pub fn team(self) -> bool {
        matches!(self, Self::Team | Self::VersusTeam)
    }
    pub fn versus(self) -> bool {
        matches!(self, Self::Versus | Self::VersusTeam)
    }
    pub fn single(self) -> bool {
        matches!(self, Self::Arcade | Self::TimeAttack | Self::Survival | Self::Team | Self::WeaponMaster)
    }
    pub fn one_round(self) -> bool {
        self.team() || self == Self::Survival
    }
    pub fn timed(self) -> bool {
        matches!(self, Self::Survival | Self::TimeAttack)
    }
    pub fn max_team(self) -> usize {
        if self == Self::VersusTeam {
            8
        } else {
            3
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Arcade => "ARCADE",
            Self::Versus => "VERSUS",
            Self::Practice => "PRACTICE",
            Self::Watch => "WATCH",
            Self::WeaponMaster => "WEAPON MASTER",
            Self::TimeAttack => "TIME ATTACK",
            Self::Survival => "SURVIVAL",
            Self::Team => "TEAM BATTLE",
            Self::VersusTeam => "VS TEAM BATTLE",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pick {
    pub fighter: usize,
    pub outfit: usize,
}
#[derive(Clone, Debug)]
pub struct Series {
    pub mode: Mode,
    pub teams: [Vec<Pick>; 2],
    pub current: [usize; 2],
    pub life: [i32; 2],
    pub elapsed: u32,
    pub cleared: u32,
    pub finished: Option<usize>,
    roster: usize,
}
impl Default for Series {
    fn default() -> Self {
        Self { mode: Mode::Arcade, teams: Default::default(), current: [0; 2], life: [LIFE; 2], elapsed: 0, cleared: 0, finished: None, roster: 0 }
    }
}
impl Series {
    pub fn push(&mut self, seat: usize, pick: Pick, limit: usize) -> bool {
        let Some(team) = self.teams.get_mut(seat) else {
            return false;
        };
        if team.len() >= limit || team.iter().any(|p| p.fighter == pick.fighter) {
            return false;
        }
        team.push(pick);
        true
    }
    pub fn begin(&mut self, mode: Mode, opening: [Pick; 2], count: usize, size: usize) {
        let mut teams = std::mem::take(&mut self.teams);
        for (id, team) in teams.iter_mut().enumerate() {
            if !mode.team() {
                team.clear();
            }
            if team.is_empty() {
                team.push(opening[id]);
                if mode.team() {
                    for i in 1..size.min(mode.max_team()).min(count) {
                        team.push(Pick { fighter: (opening[id].fighter + i) % count, outfit: 0 });
                    }
                }
            }
        }
        *self = Self { mode, teams, roster: count, ..Self::default() };
    }
    pub fn entrants(&self) -> Option<[Pick; 2]> {
        Some([*self.teams[0].get(self.current[0])?, *self.teams[1].get(self.current[1])?])
    }
    pub fn remaining(&self, i: usize) -> usize {
        self.teams[i].len().saturating_sub(self.current[i])
    }
    fn next_opposition(&mut self) {
        if self.mode == Mode::Arcade
            && self.roster == FIGHTER_IDS.len()
            && let Some(fighter) = arcade_opponent(self.teams[0][0].fighter, self.cleared)
        {
            self.teams[1][0] = Pick { fighter, outfit: 0 };
            return;
        }
        let step = if self.mode.team() { self.teams[1].len() } else { 1 };
        for opponent in &mut self.teams[1] {
            opponent.fighter = (opponent.fighter + step) % self.roster;
            opponent.outfit = 0;
        }
    }
    /// Returns true when the next bout should load. A draw is settled
    /// in the same bout by the normal round reset.
    pub fn advance(&mut self, winner: usize, health: i32) -> bool {
        if self.finished.is_some() || winner > 1 || self.roster == 0 || self.entrants().is_none() {
            return false;
        }
        let loser = 1 - winner;
        if self.mode.team() {
            self.current[loser] += 1;
            if self.remaining(loser) > 0 {
                self.life[winner] = health.clamp(1, LIFE);
                self.life[loser] = LIFE;
                return true;
            }
        }
        if self.mode.single() && winner == 0 {
            self.cleared = self.cleared.saturating_add(1);
            if self.mode == Mode::Survival || self.cleared < 8 {
                self.life = [LIFE; 2];
                if self.mode == Mode::Survival {
                    // Provisional recovery between opponents.
                    self.life[0] = (health + LIFE / 4).clamp(1, LIFE);
                }
                self.current = [0; 2];
                self.next_opposition();
                return true;
            }
        }
        self.finished = Some(winner);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn begin(mode: Mode) -> Series {
        let mut s = Series::default();
        s.begin(mode, [Pick::default(), Pick { fighter: 5, outfit: 1 }], 24, 3);
        s
    }
    #[test]
    fn a_team_keeps_its_survivor_until_eliminated() {
        let mut s = begin(Mode::VersusTeam);
        assert!(s.advance(0, 71));
        assert_eq!(s.life, [71, LIFE]);
        assert_eq!(s.entrants().unwrap()[1].fighter, 6);
        assert!(s.advance(1, 48));
        assert_eq!(s.life, [LIFE, 48]);
        assert_eq!(s.current, [1, 1]);
        assert!(s.advance(0, 30));
        assert!(!s.advance(0, 11));
        assert_eq!(s.finished, Some(0));
        assert_eq!(s.remaining(1), 0);
        assert_eq!(s.entrants(), None);
    }
    #[test]
    fn arcade_reserves_the_chapel_and_finale() {
        assert!(!Series::default().advance(0, 5));
        for hero in 0..FIGHTER_IDS.len() {
            let enemies: Vec<usize> = (0..8).map(|n| arcade_opponent(hero, n).unwrap()).collect();
            for i in 0..7 {
                assert_ne!(enemies[i], hero);
                assert!(!enemies[..i].contains(&enemies[i]));
            }
            assert_eq!(FIGHTER_IDS[enemies[7]], INFERNO);
        }
        assert_eq!(arcade_opponent(0, 6), Some(2));
        assert_eq!(arcade_opponent(15, 6), Some(18));
        assert_eq!(arcade_opponent(23, 6), Some(13));
    }
    #[test]
    fn completed_ladder_cannot_be_counted_twice() {
        for mode in [Mode::TimeAttack, Mode::Arcade, Mode::Team] {
            let mut s = begin(mode);
            let wins = if mode == Mode::Team { 24 } else { 8 };
            for _ in 1..wins {
                assert!(s.advance(0, 18));
            }
            assert!(!s.advance(0, 18));
            assert!(!s.advance(0, 18));
            assert_eq!(s.cleared, 8);
        }
    }
    #[test]
    fn survival_carries_life_and_rotates_through_the_roster() {
        let mut s = begin(Mode::Survival);
        for _ in 0..24 {
            assert!(s.advance(0, 17));
        }
        assert_eq!(s.life, [17 + LIFE / 4, LIFE]);
        assert_eq!(s.entrants().unwrap()[1].fighter, 5);
        assert!(s.advance(0, LIFE));
        assert_eq!(s.life[0], LIFE);
        assert!(!s.advance(1, 48));
        assert_eq!(s.cleared, 25);
    }
    #[test]
    fn lineups_are_independent_and_preserve_outfits() {
        let mut s = Series::default();
        let p = Pick { fighter: 2, outfit: 1 };
        for i in 0..2 {
            assert!(s.push(i, p, 2));
            assert!(!s.push(i, Pick { outfit: 0, ..p }, 2));
            assert!(s.push(i, Pick::default(), 2));
            assert!(!s.push(i, Pick { fighter: 3, outfit: 0 }, 2));
        }
        s.begin(Mode::VersusTeam, [Pick::default(); 2], 24, 2);
        assert_eq!(s.entrants(), Some([p; 2]));
    }
}
