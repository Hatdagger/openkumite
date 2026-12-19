//! The same stable IDs travel through saves, the launcher, pack directories and the web worker.
//! Keep file I/O and converter-specific formats in kumite_packs.

/// Roster offered by the current launcher and room UI. Each mode can accept fewer players.
/// Network drivers and controller assignment use the requested size independently.
pub const MAX_PLAYERS: usize = 4;

/// Minimum layout accepted by the Tekken asset loader. Tag uses its inner assets manifest
/// for this check. The outer pack format tracks converter changes independently.
pub const MIN_TEKKEN_ASSET_FORMAT: u64 = 8;

/// Shared by the DOA2 runtime and the pack inspector in the browser worker.
pub const DOA2_FORMAT: i64 = 5;
/// Selectable stage records from the US PS2 resource archive.
pub const SC2_STAGES: &[usize] = &[
    246, 20, 34, 48, 62, 76, 90, 104, 118, 132, 146, 160, 174, 181, 194, 201, 214, 221, 228, 235, 253, 260, 267, 274, 281, 288, 295, 302, 309, 316, 328, 335, 342, 349, 356, 363, 370, 377, 384, 398, 0,
];

/// The game data's parts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Part {
    /// Tekken 3: the game (required), the base.
    #[default]
    T3,
    /// Tekken 2: its fighters (optional), a pack.
    T2,
    /// Counter-Strike: its levels as arenas (optional), a pack.
    Cs,
    /// Tekken 3, the arcade game: its stages in place of the PlayStation game's (optional), a pack read as it is.
    Arcade,
    /// Tekken Tag Tournament (PlayStation 2): also the base for Tekken 4.
    Ttt,
    /// Tekken 4 (PlayStation 2): its arenas for Tekken Tag Tournament (optional), a pack read as it is; its fighters
    /// for Tekken 4 as the main game.
    T4,
    /// Virtua Fighter 4 Evolution (PlayStation 2): a game of its own (needed when it is the main game), a pack.
    Vf4,
    /// Dead or Alive 2 Hardcore (PlayStation 2).
    Doa2,
    Br1,
    Br2,
    Br3,
    Tobal2,
    Sc2,
    /// Soulcalibur (Dreamcast, USA T-1401N): its fighters and stages for Cross-fight, a pack read as it is.
    Sc1,
}

impl Part {
    /// Stable order of the Game data rows.
    pub const ALL: [Part; 14] = [Part::T3, Part::T2, Part::Cs, Part::Arcade, Part::Ttt, Part::T4, Part::Vf4, Part::Doa2, Part::Br1, Part::Br2, Part::Br3, Part::Tobal2, Part::Sc2, Part::Sc1];
    /// The packs with an `assets/` folder the game reads as it is, the first first.
    pub const LAYERED: [Part; 3] = [Part::T2, Part::Cs, Part::Arcade];
    /// The packs in installation order, Counter-Strike first and then Tekken 2.
    pub const PACKS: [Part; 2] = [Part::Cs, Part::T2];

    pub fn name(self) -> &'static str {
        match self {
            Part::T3 => "Tekken 3",
            Part::T2 => "Tekken 2",
            Part::Cs => "Counter-Strike",
            Part::Arcade => "Tekken 3 arcade",
            Part::Ttt => "Tekken Tag Tournament",
            Part::T4 => "Tekken 4",
            Part::Vf4 => "Virtua Fighter 4 Evolution",
            Part::Br1 => "Bloody Roar",
            Part::Br2 => "Bloody Roar 2",
            Part::Br3 => "Bloody Roar 3",
            Part::Tobal2 => "Tobal 2",
            Part::Sc2 => "Soulcalibur II",
            Part::Sc1 => "Soulcalibur",
            Part::Doa2 => "Dead or Alive 2 Hardcore",
        }
    }

    pub fn from_kind(kind: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.kind() == kind)
    }

    /// The pack's short name (its folder under packs/, its manifest's "pack").
    pub const fn kind(self) -> &'static str {
        match self {
            Part::T3 => "t3",
            Part::T2 => "t2",
            Part::Cs => "cs",
            Part::Arcade => "t3arcade",
            Part::Ttt => "ttt",
            Part::T4 => "t4",
            Part::Vf4 => "vf4",
            Part::Br1 => "br1",
            Part::Br2 => "br2",
            Part::Br3 => "br3",
            Part::Doa2 => "doa2",
            Part::Tobal2 => "tobal2",
            Part::Sc2 => "sc2",
            Part::Sc1 => "sc1",
        }
    }
}

/// Titles in a family enter the same front end while retaining their own game IDs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Tekken,
    BloodyRoar,
    VirtuaFighter,
    DeadOrAlive,
    Tobal,
    Soulcalibur,
}

/// The main game: the one the game plays (the Game data screen's MAIN GAME).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Game {
    #[default]
    T3,
    Ttt,
    /// Tekken 4: its fighters by its own rules (kumite_sim::t4) on its arenas.
    /// Its front end, HUD and sounds use Tag Tournament as a base.
    T4,
    Vf4,
    Doa2,
    Br1,
    Br2,
    Br3,
    Tobal2,
    Sc2,
    /// Soulcalibur (Dreamcast): Cross-fight only, so not in the launcher's list.
    Sc1,
}

impl Game {
    /// Launcher order. Optional add-ons have no standalone entry.
    pub const ALL: [Self; 10] = [Self::T3, Self::Ttt, Self::T4, Self::Vf4, Self::Doa2, Self::Br1, Self::Br2, Self::Br3, Self::Tobal2, Self::Sc2];

    pub const fn family(self) -> Family {
        match self {
            Self::T3 | Self::Ttt | Self::T4 => Family::Tekken,
            Self::Br1 | Self::Br2 | Self::Br3 => Family::BloodyRoar,
            Self::Vf4 => Family::VirtuaFighter,
            Self::Doa2 => Family::DeadOrAlive,
            Self::Tobal2 => Family::Tobal,
            Self::Sc2 | Self::Sc1 => Family::Soulcalibur,
        }
    }

    pub fn from_part(part: Part) -> Option<Self> {
        Self::ALL.into_iter().chain([Self::Sc1]).find(|game| game.part() == part)
    }

    /// Older saves can have no selection or an unrecognized ID.
    pub fn saved(kind: Option<&str>) -> Self {
        kind.and_then(Part::from_kind).and_then(Self::from_part).unwrap_or_default()
    }

    /// Its part (its pack).
    pub fn part(self) -> Part {
        match self {
            Game::T3 => Part::T3,
            Game::Ttt => Part::Ttt,
            Game::T4 => Part::T4,
            Game::Vf4 => Part::Vf4,
            Game::Doa2 => Part::Doa2,
            Game::Tobal2 => Part::Tobal2,
            Game::Sc2 => Part::Sc2,
            Game::Sc1 => Part::Sc1,
            Game::Br1 => Part::Br1,
            Game::Br2 => Part::Br2,
            Game::Br3 => Part::Br3,
        }
    }
}

mod resolve;
pub use resolve::{Decision, Inventory, PackState};

#[cfg(test)]
mod family_tests {
    use super::*;

    #[test]
    fn saved_games_keep_their_family_and_pack_identity() {
        let cases = [
            ("t3", Family::Tekken),
            ("ttt", Family::Tekken),
            ("t4", Family::Tekken),
            ("br1", Family::BloodyRoar),
            ("br2", Family::BloodyRoar),
            ("br3", Family::BloodyRoar),
            ("doa2", Family::DeadOrAlive),
            ("tobal2", Family::Tobal),
            ("sc2", Family::Soulcalibur),
            ("vf4", Family::VirtuaFighter),
        ];
        assert_eq!(cases.len(), Game::ALL.len());
        for (id, family) in cases {
            let game = Game::saved(Some(id));
            assert_eq!(game.family(), family);
            assert_eq!(game.part().kind(), id);
        }
    }
}
