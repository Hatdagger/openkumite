//! Launch decisions use only facts gathered before entering the event loop or after a data change.
//! Each game asks for its own disc first, then any shared base. Optional overlays never block Play.

use crate::{Game, Part};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum PackState {
    #[default]
    Missing,
    Incomplete,
    Available,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Inventory {
    parts: [PackState; Part::ALL.len()],
    /// The installed Tekken 3 layers match the current packs, or no layers are needed.
    pub installed: bool,
    /// Tag Tournament can play without its optional Tekken 3 extras during a refresh.
    pub ttt_installed: bool,
}

impl Inventory {
    pub fn set(&mut self, part: Part, state: PackState) {
        self.parts[part as usize] = state;
    }

    pub fn get(&self, part: Part) -> PackState {
        self.parts[part as usize]
    }

    /// Rebuild stale layers only for games with usable base packs.
    pub fn needs_install(&self) -> bool {
        self.resolve(Game::T3) == Decision::InstallLayers || self.resolve(Game::Ttt) == Decision::RefreshExtras
    }

    pub fn resolve(&self, game: Game) -> Decision {
        if !game.supported() {
            return Decision::Unsupported;
        }
        for part in game.required() {
            match self.get(part) {
                PackState::Missing => return Decision::Install(part),
                PackState::Incomplete => return Decision::Repair(part),
                PackState::Available => {}
            }
        }
        match game {
            Game::T3 if !self.installed => Decision::InstallLayers,
            Game::Ttt if !self.ttt_installed => Decision::RefreshExtras,
            _ => Decision::Ready,
        }
    }
}

impl Game {
    pub const fn supported(self) -> bool {
        true
    }

    pub fn required(self) -> impl Iterator<Item = Part> {
        let base = match self {
            Self::T4 => Some(Part::Ttt),
            Self::Br1 => Some(Part::Br2),
            Self::T3 | Self::Ttt | Self::Br2 | Self::Br3 | Self::Vf4 | Self::Doa2 | Self::Tobal2 | Self::Sc2 | Self::Sc1 => None,
        };
        std::iter::once(self.part()).chain(base)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Ready,
    Install(Part),
    Repair(Part),
    InstallLayers,
    RefreshExtras,
    Unsupported,
}

impl Decision {
    /// Destination for the launcher's next repair or disc selection.
    pub fn required_part(self) -> Option<Part> {
        match self {
            Self::Install(part) | Self::Repair(part) => Some(part),
            _ => None,
        }
    }

    /// A stale optional layer can send cold startup to Game data while still allowing manual Play.
    pub fn playable(self) -> bool {
        matches!(self, Self::Ready | Self::RefreshExtras)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_ids_round_trip_without_promoting_add_ons() {
        for (index, part) in Part::ALL.into_iter().enumerate() {
            assert_eq!(part as usize, index);
            assert_eq!(Part::from_kind(part.kind()), Some(part));
        }
        for game in Game::ALL {
            assert_eq!(Game::saved(Some(game.part().kind())), game);
        }
        for id in [None, Some("unknown"), Some("t2"), Some("cs"), Some("t3arcade")] {
            assert_eq!(Game::saved(id), Game::T3);
        }
    }

    #[test]
    fn playable_matches_the_original_requirements_for_every_pack_combination() {
        for mask in 0..(1 << Part::ALL.len()) {
            let has = |p: Part| mask & (1 << p as usize) != 0;
            let mut inventory = Inventory::default();
            for part in Part::ALL {
                if has(part) {
                    inventory.set(part, PackState::Available);
                }
            }
            for installed in [false, true] {
                inventory.installed = installed;
                for game in Game::ALL {
                    let expected = match game {
                        Game::T3 => has(Part::T3) && installed,
                        Game::Ttt => has(Part::Ttt),
                        Game::T4 => has(Part::Ttt) && has(Part::T4),
                        Game::Br1 => has(Part::Br1) && has(Part::Br2),
                        Game::Br2 => has(Part::Br2),
                        Game::Br3 => has(Part::Br3),
                        Game::Vf4 => has(Part::Vf4),
                        Game::Doa2 => has(Part::Doa2),
                        Game::Tobal2 => has(Part::Tobal2),
                        Game::Sc2 => has(Part::Sc2),
                        Game::Sc1 => has(Part::Sc1),
                    };
                    assert_eq!(inventory.resolve(game).playable(), expected, "{game:?} mask {mask}");
                }
            }
        }
    }

    #[test]
    fn distinguish_repair_from_install_and_optional_refresh() {
        let mut inventory = Inventory::default();
        assert_eq!(inventory.resolve(Game::T4), Decision::Install(Part::T4));
        inventory.set(Part::T4, PackState::Available);
        assert_eq!(inventory.resolve(Game::T4), Decision::Install(Part::Ttt));
        inventory.set(Part::Ttt, PackState::Incomplete);
        assert_eq!(inventory.resolve(Game::T4), Decision::Repair(Part::Ttt));
        inventory.set(Part::Ttt, PackState::Available);
        assert_eq!(inventory.resolve(Game::Ttt), Decision::RefreshExtras);
        assert_eq!(inventory.resolve(Game::T4), Decision::Ready);
        inventory.ttt_installed = true;
        assert_eq!(inventory.resolve(Game::Ttt), Decision::Ready);
    }
}
