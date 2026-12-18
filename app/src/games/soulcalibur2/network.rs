//! Two-player sessions share the transport, lobby and rollback driver with Cross-fight.
use super::{Game, Mode, STAGES};
use crate::games::versus::{Network, Rollback};
use anyhow::{ensure, Result};
use kumite_game::soulcalibur2::{data, Fight};
use kumite_sim::input::Pad;
use ok_soulcalibur2_converter::{fighter_slot, FIGHTER_IDS};

impl Rollback for Fight {
    type State = Fight;
    fn checkpoint(&self) -> Self {
        self.clone()
    }
    fn rewind(&mut self, saved: &Self) {
        self.clone_from(saved);
    }
    fn checksum(&self, seed: u64) -> u64 {
        Fight::checksum(self, seed)
    }
    fn step_pads(&mut self, pads: [Pad; 2]) {
        self.step(pads)
    }
}

pub(super) type Versus = Network<Fight>;
pub(super) fn load(args: &[String], game: &Game) -> Result<Option<Versus>> {
    Network::open(args, "sc2", || fingerprint(game))
}
pub(super) fn fingerprint(game: &Game) -> Result<u64> {
    ensure!(game.mode == Mode::Versus && game.cinema.is_none(), "Soulcalibur II networking requires --vs");
    let stage = STAGES[game.stage];
    let mut styles = std::collections::BTreeSet::new();
    for (i, id) in game.picks.into_iter().enumerate() {
        if matches!(id, 18 | 19) {
            let seed = stage + 3 * i + game.picks[1 - i] % 18;
            styles.extend([0, 7, 13].map(|delta| (seed + delta) % 18));
        } else {
            styles.insert(id);
        }
    }
    let key = format!("sc2-v1-{}|{:?}|{:?}|{}", env!("CARGO_PKG_VERSION"), game.picks, game.outfits, stage);
    assets_hash(&game.root, &key, Some(stage), &game.picks, styles)
}

// The pack manifest alone cannot distinguish different revisions of a style's
// commands, hit shapes and motion bank. Use the same inputs for guest fighters.
pub(in crate::games) fn assets_hash(root: &std::path::Path, key: &str, stage: Option<usize>, fighters: &[usize], styles: std::collections::BTreeSet<usize>) -> Result<u64> {
    let mut hash = 0xcbf29ce484222325_u64;
    let mut add = |data: &[u8]| {
        for &v in data {
            hash = (hash ^ u64::from(v)).wrapping_mul(0x100000001b3);
        }
    };
    // Game revisions can share a Cargo version. Mix the simulation
    // revision into Versus, spectator and Cross-fight sessions so older
    // launch, juggle and collision rules cannot enter the same match.
    add(b"sc2-combat-v2");
    add(key.as_bytes());
    if let Some(stage) = stage {
        add(&data::record(root, 3, if stage == 398 { 370 } else { stage })?);
    }
    if !fighters.is_empty() {
        add(&data::record(root, 4, 0)?);
    }
    for &id in fighters {
        add(&data::record(root, 4, fighter_slot(id))?);
    }
    for id in styles {
        add(&data::record(root, 1, FIGHTER_IDS[id] as usize)?);
        for offset in [16, 28] {
            add(&data::record(root, 4, fighter_slot(id) + offset)?);
        }
    }
    Ok(hash)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a US export in OK_SC2"]
    fn rollback_repeats_a_live_exchange_including_the_final_result() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let args = ["--vs", "--net-synctest", "6"].map(String::from);
        let mut game = Game::new(&root, &args)?;
        let mut session = game.net.take().unwrap();
        let mut fight = game.start_bout()?;
        for i in 0..700 {
            let p1 = Pad { right: true, buttons: if i % 24 == 6 { 1 } else { 0 }, ..Default::default() };
            let p2 = Pad { left: true, buttons: if i % 47 == 6 { 2 } else { 0 }, ..Default::default() };
            session.step(&mut fight, [p1, p2])?;
        }
        assert!(fight.actors.iter().any(|p| p.life < 200) || fight.wins != [0, 0]);
        assert!(session.report(&fight)["resimulated"].as_u64().unwrap() > 0);
        Ok(())
    }
}
