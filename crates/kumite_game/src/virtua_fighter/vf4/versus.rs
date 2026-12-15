//! Local VS session results. Character reselection starts a fresh session;
//! rematches retain its wins (pauVsResultInit / game_vs_retry).
use crate::virtua_fighter::vf4;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Personal records survive rematches, character reselection and application
/// restarts. Each local player has a separate record for each character.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Records {
    pub players: [BTreeMap<String, Personal>; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personal {
    pub wins: u32,
    pub losses: u32,
    /// Evolution's rank index, starting at 10th kyu. Rank progression is
    /// separate from these match counters and is not implemented here.
    pub rank: u8,
}

impl Records {
    pub fn get(&self, side: usize, character: &str) -> Personal {
        self.players.get(side).and_then(|p| p.get(character)).copied().unwrap_or_default()
    }

    pub fn finish(&mut self, characters: [&str; 2], profiles: [usize; 2], winner: Option<usize>) {
        let Some(winner) = winner.filter(|&w| w < 2) else { return };
        for (side, character) in characters.into_iter().enumerate() {
            let Some(player) = self.players.get_mut(profiles[side]) else { continue };
            let record = player.entry(character.to_owned()).or_default();
            let counter = if side == winner { &mut record.wins } else { &mut record.losses };
            *counter = counter.saturating_add(1).min(99_999);
        }
    }
}

/// The two built-in profiles are selected independently for every character.
/// If both sides use the same character, switching exchanges their profiles.
#[derive(Clone, Debug)]
pub struct Profiles(pub [[usize; vf4::menu::ROSTER.len()]; 2]);

impl Default for Profiles {
    fn default() -> Self {
        Self([[0; vf4::menu::ROSTER.len()], [1; vf4::menu::ROSTER.len()]])
    }
}

impl Profiles {
    pub fn selected(&self, side: usize, character: usize) -> usize {
        self.0.get(side).and_then(|s| s.get(character)).copied().unwrap_or(0)
    }

    pub fn switch(&mut self, side: usize, characters: [usize; 2]) {
        if side >= 2 || characters.iter().any(|&c| c >= vf4::menu::ROSTER.len()) {
            return;
        }
        let character = characters[side];
        self.0[side][character] ^= 1;
        if characters[0] == characters[1] {
            self.0[1 - side][character] = 1 - self.0[side][character];
        }
    }

    pub fn moved(&mut self, side: usize, characters: [usize; 2]) {
        if side < 2 && characters[0] == characters[1] && characters[0] < vf4::menu::ROSTER.len() {
            self.0[side][characters[side]] = 1 - self.0[1 - side][characters[side]];
        }
    }
}

impl Personal {
    /// Console_Selector_DispPlayerInfo shows one decimal place, clamps a
    /// nonzero percentage to at least 0.1, and reserves 100 for no losses.
    pub fn percentage(&self) -> String {
        let total = u64::from(self.wins) + u64::from(self.losses);
        if total == 0 || self.wins == 0 {
            return "0.0".into();
        }
        if self.losses == 0 {
            return "100".into();
        }
        let tenths = ((u64::from(self.wins) * 2000 + total) / (total * 2)).clamp(1, 999);
        format!("{}.{:01}", tenths / 10, tenths % 10)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Rematch,
    CharacterSelect,
    MainMenu,
}

#[derive(Clone, Debug, Default)]
pub struct Versus {
    pub wins: [u32; 2],
    pub selected: usize,
    pub showing_result: bool,
}

impl Versus {
    pub fn finish(&mut self, winner: Option<usize>) {
        if self.showing_result {
            return;
        }
        if let Some(win) = winner.and_then(|side| self.wins.get_mut(side)) {
            *win = win.saturating_add(1);
        }
        self.selected = 0;
        self.showing_result = true;
    }

    pub fn move_cursor(&mut self, delta: i32) {
        self.selected = (self.selected as i32 + delta).clamp(0, 2) as usize;
    }

    pub fn action(&self) -> Action {
        match self.selected {
            0 => Action::Rematch,
            1 => Action::CharacterSelect,
            _ => Action::MainMenu,
        }
    }

    pub fn rematch(&mut self) {
        self.showing_result = false;
        self.selected = 0;
    }

    pub fn percentages(&self) -> [u32; 2] {
        let total = u64::from(self.wins[0]) + u64::from(self.wins[1]);
        if total == 0 {
            return [0, 0];
        }
        // pauMakeVsEndMenu 0x232400 rounds to nearest, then floors the
        // smaller share if independent rounding would not sum to 100.
        let mut ratios = self.wins.map(|wins| ((u64::from(wins) * 200 + total) / (total * 2)) as u32);
        if ratios.iter().sum::<u32>() != 100 {
            for (i, wins) in self.wins.iter().enumerate() {
                if u64::from(*wins) * 2 <= total {
                    ratios[i] = (u64::from(*wins) * 100 / total) as u32;
                }
            }
        }
        ratios
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Personal, Profiles, Records, Versus};

    #[test]
    fn dural_has_independent_profiles_and_never_blocks_the_other_side() {
        let mut profiles = Profiles::default();
        profiles.switch(0, [0, 15]);
        assert_eq!(profiles.selected(0, 0), 1);
        assert_eq!(profiles.selected(1, 15), 1);
        profiles.switch(1, [15, 15]);
        assert_eq!([profiles.selected(0, 15), profiles.selected(1, 15)], [1, 0]);
        let mut records = Records::default();
        records.finish(["DUR", "DUR"], [profiles.selected(0, 15), profiles.selected(1, 15)], Some(1));
        assert_eq!(records.get(1, "DUR").losses, 1);
        assert_eq!(records.get(0, "DUR").wins, 1);
    }

    #[test]
    fn switching_profiles_is_per_character_and_exchanges_a_mirror_match() {
        let mut p = Profiles::default();
        p.switch(0, [7, 14]);
        assert_eq!(p.selected(0, 7), 1);
        assert_eq!(p.selected(0, 8), 0);
        p.moved(1, [7, 7]);
        assert_eq!(p.selected(1, 7), 0);
        p.switch(0, [7, 7]);
        assert_eq!([p.selected(0, 7), p.selected(1, 7)], [0, 1]);
        let mut records = Records::default();
        records.finish(["JDK", "MUE"], [1, 0], Some(0));
        assert_eq!(records.get(1, "JDK").wins, 1);
        assert_eq!(records.get(0, "MUE").losses, 1);
        assert_eq!(records.get(0, "JDK"), Personal::default());
    }

    #[test]
    fn personal_records_are_separate_from_session_and_character() {
        let mut r = Records::default();
        r.finish(["JDK", "MUE"], [0, 1], Some(0));
        r.finish(["JDK", "JDK"], [0, 1], Some(1));
        r.finish(["JDK", "MUE"], [0, 1], None);
        let restored: Records = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(restored.get(0, "JDK"), Personal { wins: 1, losses: 1, rank: 0 });
        assert_eq!(restored.get(1, "MUE").losses, 1);
        assert_eq!(restored.get(1, "JDK").wins, 1);
        assert_eq!(restored.get(0, "MUE"), Personal::default());
        for (wins, losses, percent) in [(0, 0, "0.0"), (1, 0, "100"), (1, 2, "33.3"), (2, 1, "66.7"), (1, 9999, "0.1"), (9999, 1, "99.9")] {
            assert_eq!(Personal { wins, losses, rank: 0 }.percentage(), percent);
        }
    }

    #[test]
    fn results_wait_for_a_choice_and_rematches_keep_session_wins() {
        // Live retail: first win shows 1 / 0 and 100% / 0%, default Re-match.
        // Up on that row stays there; character select clears both counts.
        let mut v = Versus::default();
        v.finish(Some(0));
        v.finish(Some(0));
        assert_eq!(v.wins, [1, 0]);
        assert_eq!(v.percentages(), [100, 0]);
        v.move_cursor(-1);
        assert_eq!(v.action(), Action::Rematch);
        v.rematch();
        assert!(!v.showing_result);
        v.finish(Some(1));
        assert_eq!(v.wins, [1, 1]);
        assert_eq!(v.percentages(), [50, 50]);
        v.move_cursor(1);
        assert_eq!(v.action(), Action::CharacterSelect);
        v.move_cursor(1);
        v.move_cursor(1);
        assert_eq!(v.action(), Action::MainMenu);
        assert_eq!(Versus::default().wins, [0, 0]);
    }

    #[test]
    fn original_percentage_rounding_keeps_the_total_at_one_hundred() {
        for (wins, expected) in [([1, 2], [33, 67]), ([1, 7], [12, 88]), ([7, 1], [88, 12]), ([0, 0], [0, 0])] {
            assert_eq!(Versus { wins, ..Default::default() }.percentages(), expected);
        }
    }
}
