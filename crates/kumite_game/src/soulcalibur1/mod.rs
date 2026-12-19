//! Soulcalibur (Dreamcast, USA): a Cross-fight participant read from the player's own disc archives (the pack's
//! `sc1/HUMAN.DAT`) through ok_soulcalibur_dc_converter.
//!
//! The converter gives each fighter's skeleton and motions. What each motion is for (stance, walk, guard, each
//! attack and its live frames) is read from the pack's `sc1/moves/fNN.json`, which the per-fighter work derives
//! from the disc; without one the fighter stands in its first motion and cannot attack. Nothing here names a
//! fighter's moves.
pub mod borrow;
pub mod common;
pub mod guest;
pub mod moves;
pub mod rig;
pub mod weapon;

use anyhow::{Context, Result};
use ok_soulcalibur_dc_converter::{fighters, motion::Motion};
use std::path::Path;

/// The pack folder the disc's archives are kept in.
pub const DIR: &str = "sc1";

/// A fighter group's slot in `HUMAN.DAT` from its catalog id (`sc1:<group>`).
pub fn group(id: &str) -> Result<usize> {
    let g: usize = id.trim().parse().with_context(|| format!("invalid Soulcalibur fighter {id:?}"))?;
    anyhow::ensure!(fighters::NAMES.get(g).is_some_and(|n| !n.is_empty()), "Soulcalibur fighter {g} has no costumes");
    Ok(g)
}

/// A fighter's costume (`slot` 0-3) from the pack: its model and texture pages.
pub fn costume(root: &Path, group: usize, slot: usize) -> Result<fighters::Costume> {
    let human = kumite_fs::read(&root.join(DIR).join("HUMAN.DAT")).context("Missing Soulcalibur HUMAN.DAT")?;
    costume_in(&human, group, slot)
}

/// Fighter `group`'s weapon: the first of `HUMAN.DAT`'s weapon slots that holds one (`None`: it has none).
pub fn weapon(root: &Path, group: usize) -> Result<Option<fighters::Costume>> {
    let human = kumite_fs::read(&root.join(DIR).join("HUMAN.DAT")).context("Missing Soulcalibur HUMAN.DAT")?;
    let entries = ok_soulcalibur_dc_converter::olnk::entries(&human)?;
    for slot in fighters::WEAPONS {
        match entries.get(group * fighters::SLOTS + slot) {
            Some(pkg) if !pkg.is_empty() => return fighters::weapon(pkg, group, slot).map(Some),
            _ => {}
        }
    }
    Ok(None)
}

/// The hand bones a weapon's first two pieces are held in when the pack has no `sc1/mounts.json` (an older pack):
/// a guess by eye. A newer pack places every piece as the game does ([`weapon`]).
pub const HANDS: [usize; 2] = [6, 10];

fn costume_in(human: &[u8], group: usize, slot: usize) -> Result<fighters::Costume> {
    anyhow::ensure!(slot < 4, "Soulcalibur costume {slot} out of range");
    let entries = ok_soulcalibur_dc_converter::olnk::entries(human)?;
    let pkg = entries.get(group * fighters::SLOTS + slot).with_context(|| format!("no Soulcalibur fighter {group} costume {slot}"))?;
    anyhow::ensure!(!pkg.is_empty(), "Soulcalibur fighter {group} has no costume {slot}");
    fighters::costume(pkg, group, slot)
}

/// A fighter as read from the pack: its first costume's skeleton and its motions.
pub struct Fighter {
    pub group: usize,
    /// whose motions and moves it fights with: its own group, or the lender a borrowing fighter (Edge Master,
    /// Inferno) took them from this round (see [`borrow`])
    pub moves_of: usize,
    pub rig: rig::Rig,
    pub motions: Vec<Motion>,
    pub moves: moves::Moves,
}

impl Fighter {
    pub fn load(root: &Path, group: usize) -> Result<Self> {
        let human = kumite_fs::read(&root.join(DIR).join("HUMAN.DAT")).context("Missing Soulcalibur HUMAN.DAT")?;
        Self::load_in(root, &human, group, group)
    }

    /// Fighter `group`'s skeleton with the motions and moves of group `moves_of` (`HUMAN.DAT` already read).
    pub(crate) fn load_in(root: &Path, human: &[u8], group: usize, moves_of: usize) -> Result<Self> {
        let costume = costume_in(human, group, 0)?;
        let mut skipped = 0;
        // (Edge Master and Inferno have no motion slot of their own: they stand in their rest pose until a lender
        // is picked; see `borrow`)
        // the shared motion bank (numbers 4096 and up: most of Ivy's moves); an older pack has none
        let cinit = kumite_fs::read(&root.join(DIR).join("CINIT.DAT")).ok();
        let mut motions = fighters::motions_with_shared(human, cinit.as_deref(), moves_of, &mut |_, _| skipped += 1).unwrap_or_else(|e| {
            log::info!("Soulcalibur fighter {moves_of}: no motions ({e:#})");
            Vec::new()
        });
        if skipped > 0 {
            log::info!("Soulcalibur fighter {moves_of}: {skipped} motions not read");
        }
        // keyframed motions (walks among them) give the hands and feet; the limbs are solved for this skeleton
        ok_soulcalibur_dc_converter::reach::solve_all(&mut motions, &costume.model);
        let moves = moves::Moves::load(root, moves_of, &motions)?;
        Ok(Self { group, moves_of, rig: rig::Rig::new(&costume.model), motions, moves })
    }

    /// Its motion by index in `HUMAN.DAT`'s table (4096 and up: `CINIT.DAT`'s shared bank), if it was read.
    pub fn motion(&self, index: usize) -> Option<&Motion> {
        self.motions.iter().find(|m| m.index == index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Your own disc, converted and read back: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    #[test]
    #[ignore]
    fn fighters_attack_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        // where the game has Mitsurugi wear his pieces: the blade in the right hand (slot 8), the sheath on the hips (13)
        let mounts = weapon::mounts(&root, 0).context("no weapon mounts")?;
        assert_eq!(mounts.iter().map(|m| m.slot).collect::<Vec<_>>(), [Some(8), Some(13)]);
        // and his strings: A, A and B, B
        let m = Fighter::load(&root, 0)?;
        for b in [1, 2] {
            assert!(m.moves.strike(b).is_some_and(|s| moves::pick(&s.next, b).is_some()), "{:?}", m.moves.strikes);
        }
        // (group, name, a two-button strike its standing list gives: Seung Mina B+K, Taki A+K, Voldo A+B)
        for (group, name, two) in [(1, "Seung Mina", 2 | 4), (2, "Taki", 1 | 4), (4, "Voldo", 1 | 2)] {
            let f = Fighter::load(&root, group)?;
            // walks may be None: their motions use the second packing, not read yet
            assert!(f.moves.known && f.moves.guard.is_some(), "{name}: {:?}", f.moves);
            for b in ["a", "b", "k"] {
                let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("{name}: no {b} strike"))?;
                assert!(f.motion(s.motion).is_some_and(|m| s.live[1] < m.frames.len() as u32), "{name}: {s:?}");
            }
            assert!(f.moves.strike(two).is_some_and(|s| s.buttons.contains('+')), "{name}: {:?}", f.moves.strikes);
            // docs/fighter-heights.md's pose: head over the ankles on the stance's first frame
            let w = guest::Guest::load(&root, group)?.matrices();
            let y = |b: usize| w[b].w_axis.y;
            println!("{name} pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        }
        Ok(())
    }

    /// Mitsurugi (group 0) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// His walk motions use the second motion packing, which is not read yet, so he walks in his stance.
    #[test]
    #[ignore]
    fn mitsurugi_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f00");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 0)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        for b in ["a", "b", "k", "a+b", "b+k", "a+k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        // kicks hit with a foot, sword strikes with a hand
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)));
        assert!(f.moves.strike(1).is_some_and(|s| [6, 10].contains(&s.bone)));
        let w = guest::Guest::load(&root, 0)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Mitsurugi pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Maxi (group 3) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// His A+K starts a loop-stance change (mot_RUchi_LUchi), not a strike, so it has none; his B+K
    /// (mot_Just_BK) is the first hit of a nunchaku flurry, 5 damage. His walks use the second motion packing,
    /// which is not read yet.
    #[test]
    #[ignore]
    fn maxi_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f03");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 3)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        // his walks use the second (keyframed) packing, read since converter PR 4
        assert!(f.moves.walk_forward.is_some() && f.moves.walk_back.is_some(), "{:?}", f.moves);
        for b in ["a", "b", "k", "a+b", "b+k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert!(!f.moves.strikes.iter().any(|s| s.buttons == "a+k"), "A+K changes stance");
        // the kick hits with a foot, nunchaku strikes with a hand
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)));
        assert!(f.moves.strike(1).is_some_and(|s| [6, 10].contains(&s.bone)));
        // every motion read stays near the origin (garbage from a misread packing lands metres away)
        // (own motions only: the shared bank's throws and ring-out falls do travel that far)
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 3)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Maxi pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Sophitia (group 5) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// Her neutral A+B (mot_Gatk_Catch, an attack-catching parry) and B+K (mot_Std_Sshield, a shield parry) have
    /// no hit of their own, so she has no strike on them; her A+K (mot_Std_AK) is a kick.
    #[test]
    #[ignore]
    fn sophitia_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f05");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 5)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        // (walks: null until the second motion packing is read, PR 16; not asserted so either order of merging passes)
        for b in ["a", "b", "k", "a+k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert!(!f.moves.strikes.iter().any(|s| s.buttons == "a+b" || s.buttons == "b+k"), "A+B and B+K are parries");
        // one-handed sword: A and B swing the same hand; the kicks land with a foot
        let hand = |b: u8| f.moves.strike(b).map(|s| s.bone);
        assert!(hand(1).is_some_and(|b| [6, 10].contains(&b)) && hand(1) == hand(2), "{:?}", f.moves.strikes);
        for kick in [4, 1 | 4] {
            assert!(f.moves.strike(kick).is_some_and(|s| [14, 17].contains(&s.bone)), "{:?}", f.moves.strikes);
        }
        // (own motions only: the shared bank's throws and ring-out falls do travel that far)
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 5)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Sophitia pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Rock (group 7) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// His neutral A+K and B+K fall back on his A and B (the game's list has no move of their own there), so he
    /// has no strike on them; his A+B (mot_Std_AB) swings the axe with the other hand's bone. His walks use the
    /// first motion packing, so they are read with or without the second-packing work.
    #[test]
    #[ignore]
    fn rock_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f07");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 7)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        assert!(f.moves.walk_forward.is_some() && f.moves.walk_back.is_some(), "{:?}", f.moves);
        for b in ["a", "b", "k", "a+b"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert!(!f.moves.strikes.iter().any(|s| s.buttons == "b+k" || s.buttons == "a+k"), "B+K and A+K fall back on B and A");
        // a two-handed axe: A, B and A+B land with a hand, the kick with a foot
        for weapon in [1, 2, 1 | 2] {
            assert!(f.moves.strike(weapon).is_some_and(|s| [6, 10].contains(&s.bone)), "{:?}", f.moves.strikes);
        }
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)), "{:?}", f.moves.strikes);
        // (own motions only: the shared bank's throws and ring-out falls do travel that far)
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        for w in [f.moves.walk_forward, f.moves.walk_back].into_iter().flatten() {
            let m = f.motion(w).context("walk")?;
            let (a, b) = (m.frames[0].root, m.frames[m.frames.len() - 1].root);
            println!("Rock walk {w}: {} frames, root {a:?} -> {b:?}", m.frames.len());
        }
        let w = guest::Guest::load(&root, 7)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Rock pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Ivy (group 10) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// Most of her moves, her standing A, B and K among them, use motions of the shared bank in `CINIT.DAT`
    /// (numbers 4096 and up). Her neutral A+B falls back on A; her B+K and A+K need conditions, so she has no
    /// two-button strike. Her walks use the second motion packing (read with PR 16; not asserted either way).
    #[test]
    #[ignore]
    fn ivy_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f10");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 10)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        for b in ["a", "b", "k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(s.motion >= fighters::SHARED, "{b} comes from the shared bank: {s:?}");
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 3, "{:?}", f.moves.strikes);
        // the snake sword's A and B land with a hand, the kick with a foot
        for weapon in [1, 2] {
            assert!(f.moves.strike(weapon).is_some_and(|s| [6, 10].contains(&s.bone)), "{:?}", f.moves.strikes);
        }
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)), "{:?}", f.moves.strikes);
        // (own motions only: the shared bank's throws and ring-out falls do travel that far)
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 10)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Ivy pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Lizardman (group 13) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// His Museum profile gives his style as Gyulkus ("Rapid Ares Style"), Sophitia's: his hit records repeat hers
    /// (A 13, B 16, K 16, A+K 38) on motions of his own. B+K is the shield parry (mot_Std_Sshield, no hit) and A+B
    /// falls back on A (he has no attack-catch), so neither is a strike. Walks: second motion packing (PR 16).
    #[test]
    #[ignore]
    fn lizardman_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f13");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 13)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        for b in ["a", "b", "k", "a+k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(s.motion < fighters::SHARED, "{b} is his own motion: {s:?}");
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 4, "A+B falls back on A, B+K is the shield parry: {:?}", f.moves.strikes);
        // sword in one hand: A and B swing the same hand; the kicks land with a foot
        let hand = |b: u8| f.moves.strike(b).map(|s| s.bone);
        assert!(hand(1).is_some_and(|b| [6, 10].contains(&b)) && hand(1) == hand(2), "{:?}", f.moves.strikes);
        for kick in [4, 1 | 4] {
            assert!(f.moves.strike(kick).is_some_and(|s| [14, 17].contains(&s.bone)), "{:?}", f.moves.strikes);
        }
        // (own motions only: the shared bank's throws and ring-out falls do travel that far)
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 13)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Lizardman pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Astaroth (group 17, ASTAROTH in the voice-test list and roster, Giant Ax "Kulutues", 6' 4" in his Museum
    /// profile) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`. His standing
    /// A, B, K and A+B hit records repeat Rock's (A 33, B 43, K 30, A+B 36) on motions of his own. His B+K
    /// (mot_Std_BK1, the opening hit of a grab) tests the alternate flag (condition 0xAF), which is clear for him;
    /// A+K falls back on A, so it is no strike of its own.
    #[test]
    #[ignore]
    fn astaroth_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f17");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 17)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        assert!(f.moves.walk_forward.is_some() && f.moves.walk_back.is_some(), "{:?}", f.moves);
        for b in ["a", "b", "k", "a+b", "b+k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(s.motion < fighters::SHARED, "{b} is his own motion: {s:?}");
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 5, "A+K falls back on A: {:?}", f.moves.strikes);
        // the axe lands with a hand (A, B, A+B, B+K), the kick with a foot
        for weapon in [1, 2, 1 | 2, 2 | 4] {
            assert!(f.moves.strike(weapon).is_some_and(|s| [6, 10].contains(&s.bone)), "{:?}", f.moves.strikes);
        }
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)), "{:?}", f.moves.strikes);
        // (own motions only: the shared bank's throws and ring-out falls do travel that far)
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        for w in [f.moves.walk_forward, f.moves.walk_back].into_iter().flatten() {
            let m = f.motion(w).context("walk")?;
            let (a, b) = (m.frames[0].root, m.frames[m.frames.len() - 1].root);
            println!("Astaroth walk {w}: {} frames, root {a:?} -> {b:?}", m.frames.len());
        }
        let w = guest::Guest::load(&root, 17)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Astaroth pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// The alternate-flag conditions and multi-hit strikes, from your own disc:
    /// `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`. Hwangseong and Seung Mina take the "sub"
    /// versions of the two-button moves they share; Xianghua and Astaroth get two-button strikes
    /// that test the flag; Kilik's A+B hits five times and Maxi's B+K twice.
    #[test]
    #[ignore]
    fn conditioned_and_multi_hit_strikes_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_conditions");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let moves = |g: usize| Fighter::load(&root, g).map(|f| f.moves);
        let on = |m: &moves::Moves, b: &str| m.strikes.iter().find(|s| s.buttons == b).cloned();
        let (mina, hwang) = (moves(1)?, moves(8)?);
        // (her flag is set too: record g + 1 of the character table is group g)
        assert!(on(&mina, "a+b").is_some() && on(&mina, "a+k").is_some(), "{:?}", mina.strikes);
        assert!(on(&hwang, "a+b").is_some_and(|s| s.then.len() == 1) && on(&hwang, "a+k").is_some(), "{:?}", hwang.strikes);
        assert!(on(&moves(12)?, "a+b").is_some_and(|s| s.damage == 20), "Xianghua's A+B");
        assert!(on(&moves(17)?, "b+k").is_some(), "Astaroth's B+K");
        let ab = on(&moves(11)?, "a+b").context("Kilik's A+B")?;
        let hits: Vec<_> = ab.hits().collect();
        assert_eq!(hits.len(), 5, "{ab:?}");
        assert!(hits.windows(2).all(|w| w[0].live[1] < w[1].live[0]), "{ab:?}");
        assert!(on(&moves(3)?, "b+k").is_some_and(|s| s.then.len() == 1), "Maxi's B+K flurry");
        Ok(())
    }
    /// Edge Master (group 15, "The Master of Blades", 5' 9" in his Museum profile) from your own disc:
    /// `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`. He has no motions of his own: each round
    /// he fights with a lender's motions and moves on his own skeleton, drawn from the 17 fighters who have them,
    /// never the same as a recent round.
    #[test]
    #[ignore]
    fn edge_master_borrows_a_moveset_each_round() -> Result<()> {
        use crate::crossover::Phase;
        use glam::Vec3;
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f15");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let human = kumite_fs::read(&root.join(DIR).join("HUMAN.DAT"))?;
        let lenders = borrow::Lenders::load(&root, &human, 15)?.context("Edge Master borrows")?;
        assert_eq!(lenders.pool, [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 16, 17, 19]);
        assert!(borrow::Lenders::load(&root, &human, 0)?.is_none(), "Mitsurugi has moves of his own");
        // every lender's moves work on his skeleton
        for &l in &lenders.pool {
            let f = lenders.fighter(l, Some(&human)).with_context(|| format!("lender {l}"))?;
            assert_eq!((f.group, f.moves_of), (15, l));
            assert!(f.moves.known && f.motion(f.moves.stance).is_some() && f.moves.strikes.len() >= 3, "lender {l}: {:?}", f.moves);
            for s in &f.moves.strikes {
                assert!(f.motion(s.motion).is_some_and(|m| s.live[1] < m.frames.len() as u32), "lender {l}: {s:?}");
            }
        }
        // rounds: a new lender after each round fought, none repeated within the recent window
        let mut g = guest::Guest::load(&root, 15)?;
        let (a, b) = (Vec3::new(-1.5, 0., 0.), Vec3::new(1.5, 0., 0.));
        let other = kumite_sim::crossover::View { position: b, ..Default::default() };
        g.reset(a, b);
        g.reset(a, b);
        assert_eq!(g.picks.len(), 1, "resets before the round keep one draw");
        for round in 0..12 {
            for _ in 0..30 + round * 7 {
                g.step(Default::default(), &other, Vec3::X, Phase::Fight);
            }
            g.reset(a, b);
        }
        assert_eq!(g.picks.len(), 13);
        assert!(g.picks.windows(2).all(|w| w[0] != w[1]), "{:?}", g.picks);
        assert_eq!(g.fighter.moves_of, *g.picks.last().context("a pick")?);
        println!("Edge Master's lenders: {:?}", g.picks);
        // the other side draws its own sequence
        let mut h = guest::Guest::load(&root, 15)?;
        h.reset(b, a);
        println!("other side's first lender: {:?}", h.picks);
        let w = g.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Edge Master pose (as {}) {:.1} cm", g.fighter.moves_of, (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Siegfried (group 6) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// His neutral A+B falls back on his A (his own A+B moves need conditions), and his B+K (direction 0, any
    /// direction) enters the Chief Hold stance (mot_Hld_Up_Start), which has no hit record, so neither is a strike.
    /// His A+K (mot_Std_AK) is a kick. (Walks are left unchecked: they come with the second motion packing.)
    #[test]
    #[ignore]
    fn siegfried_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f06");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 6)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        for b in ["a", "b", "k", "a+k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert!(!f.moves.strikes.iter().any(|s| s.buttons == "a+b" || s.buttons == "b+k"), "{:?}", f.moves.strikes);
        // the kicks hit with a foot, zweihander strikes with a hand
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)));
        assert!(f.moves.strike(1 | 4).is_some_and(|s| [14, 17].contains(&s.bone)));
        assert!(f.moves.strike(1).is_some_and(|s| [6, 10].contains(&s.bone)));
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 6)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Siegfried pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Hwangseong (group 8, HWANG in the voice-test list, "Hwang Sung Kyung" in his Museum profile) from your own
    /// disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`. His neutral A+B, B+K and A+K
    /// fall back on his A and B (his own A+B and A+K, mot_Std_ABsub / mot_Std_AKsub, need a condition), so only
    /// A, B and K are strikes. His walks use the first motion packing, so they are read with or without the walks
    /// change; the test leaves them unchecked.
    #[test]
    #[ignore]
    fn hwangseong_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f08");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 8)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        for b in ["a", "b", "k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 5, "his A+B and A+K need the alternate flag (read since the move-conditions change): {:?}", f.moves.strikes);
        // the kick hits with a foot, the Chinese blade with a hand
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)));
        assert!(f.moves.strike(1).is_some_and(|s| [6, 10].contains(&s.bone)));
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 8)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Hwangseong pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Kilik (group 11, KILIK in the voice-test list, 5' 6" in his Museum profile) from your own disc:
    /// `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`. All six presses are strikes from his
    /// standing list: A, B, K and his own A+B (mot_Std_AB, the first hit of a five-hit rod flurry), B+K (mot_Std_BK,
    /// a slow 50-damage overhead) and A+K (mot_Std_AK, the first of two hits). His walks use the first motion
    /// packing, so they are read with or without the walks change.
    #[test]
    #[ignore]
    fn kilik_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f11");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 11)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert!(f.moves.walk_forward.is_some() && f.moves.walk_back.is_some(), "{:?}", f.moves);
        for b in ["a", "b", "k", "a+b", "b+k", "a+k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 6, "{:?}", f.moves.strikes);
        // the kick hits with a foot, every other strike with the rod in a hand
        for s in &f.moves.strikes {
            assert_eq!([14, 17].contains(&s.bone), s.buttons == "k", "{s:?}");
        }
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 11)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Kilik pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Xianghua (group 12, XIANGHUA in the roster after KILIK, 5' 0" in her Museum profile) from your own disc:
    /// `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`. A, B and K strike from her standing
    /// list. Her own A+B (mot_Std_AB) and A+K (mot_Std_AK, no hit record) need condition 0xAF, which is
    /// not decoded yet, so neutral A+B and A+K fall back on her A and B+K on her B (dropped as repeats).
    #[test]
    #[ignore]
    fn xianghua_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f12");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 12)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert!(f.moves.walk_forward.is_some() && f.moves.walk_back.is_some(), "{:?}", f.moves);
        // her walks use the first motion packing, so they load with or without the walks change
        for w in [f.moves.walk_forward, f.moves.walk_back].into_iter().flatten() {
            assert!(f.motion(w).is_some_and(|m| !m.frames.is_empty()), "walk motion {w} is not read");
        }
        for b in ["a", "b", "k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 4, "her A+B needs the alternate flag (read since the move-conditions change): {:?}", f.moves.strikes);
        // the kick hits with a foot, her sword strikes with a hand
        for s in &f.moves.strikes {
            assert_eq!([14, 17].contains(&s.bone), s.buttons == "k", "{s:?}");
        }
        for m in &f.motions {
            assert!(m.index >= 4096 || m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 12)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Xianghua pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Nightmare (group 16, NIGHTMARE in the voice-test list after YOSHIMITSU, "Azure Nightmare", 5' 6" in his
    /// Museum profile) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// In this game he fights in Siegfried's style: his hit records and standing list match Siegfried's (group 6)
    /// on his own motions, so A, B, K and A+K strike, neutral A+B falls back on his A (his mot_Std_AB needs a
    /// condition) and B+K enters the Chief Hold stance (mot_Hld_Up_Start, no hit record). Walks are left unchecked:
    /// they come with the second motion packing.
    #[test]
    #[ignore]
    fn nightmare_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f16");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 16)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        for b in ["a", "b", "k", "a+k"] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage > 0 && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 4, "{:?}", f.moves.strikes);
        // the kicks (K and A+K) hit with a foot, Soul Edge strikes with a hand
        for s in &f.moves.strikes {
            assert_eq!([14, 17].contains(&s.bone), s.buttons.contains('k'), "{s:?}");
        }
        for m in &f.motions {
            assert!(m.index >= 4096 || m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 8.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 16)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Nightmare pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Yoshimitsu (group 14) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// His own actions are named `mot_yos_*`. Standing A, B and K are his only neutral strikes, on hit records that
    /// repeat Mitsurugi's (A 14, B 21, K 15). A+B (`mot_yos_8AB`), B+K (`mot_yos_2BK`, the sitting meditation) and
    /// A+K (`mot_yos_AK`, a parry that jumps to guard impacts) have no hit record, so none of them is a strike.
    #[test]
    #[ignore]
    fn yoshimitsu_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f14");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 14)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        for (b, damage) in [("a", 14), ("b", 21), ("k", 15)] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(s.motion < fighters::SHARED, "{b} is his own motion: {s:?}");
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage == damage && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 3, "A+B, B+K and A+K have no hit record: {:?}", f.moves.strikes);
        // katana swings with a hand, the kick lands with a foot
        assert!(f.moves.strike(1).is_some_and(|s| [6, 10].contains(&s.bone)), "{:?}", f.moves.strikes);
        assert!(f.moves.strike(2).is_some_and(|s| [6, 10].contains(&s.bone)), "{:?}", f.moves.strikes);
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)), "{:?}", f.moves.strikes);
        // (own motions only: the shared bank's throws and ring-out falls do travel that far; his own
        // mot_yos_66BK_AB leap, motion 95, reaches 8.9 m)
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 10.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 14)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Yoshimitsu pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Cervantes (group 19) from your own disc: `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`.
    /// Standing A, B and K strike, and A+B (`mot_Std_AB`) runs on to a second hit (`mot_Std_AB2`, 30 damage) on the
    /// same motion. B+K (`mot_Std_BK`) and A+K (`mot_Std_AK`) are guard impacts with no hit record of their own (a
    /// successful one goes on to `mot_Std_BK_GUN` or `mot_AK_ImpThrow`), so neither is a strike.
    #[test]
    #[ignore]
    fn cervantes_attacks_from_a_converted_pack() -> Result<()> {
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f19");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let f = Fighter::load(&root, 19)?;
        assert!(f.moves.known && f.moves.guard.is_some() && f.moves.hit.is_some() && f.moves.down.is_some(), "{:?}", f.moves);
        assert!(f.moves.walk_forward.is_some() && f.moves.walk_back.is_some(), "{:?}", f.moves);
        assert_ne!(f.moves.stance, f.motions[0].index, "the stance comes from the table, not the first motion");
        for (b, damage) in [("a", 14), ("b", 21), ("k", 15), ("a+b", 20)] {
            let s = f.moves.strikes.iter().find(|s| s.buttons == b).with_context(|| format!("no {b} strike"))?;
            assert!(s.motion < fighters::SHARED, "{b} is his own motion: {s:?}");
            assert!(f.motion(s.motion).is_some_and(|m| s.live[0] <= s.live[1] && s.live[1] < m.frames.len() as u32), "{s:?}");
            assert!(s.damage == damage && [6, 10, 14, 17].contains(&s.bone), "{s:?}");
        }
        assert_eq!(f.moves.strikes.len(), 4, "B+K and A+K are guard impacts: {:?}", f.moves.strikes);
        let ab = f.moves.strikes.iter().find(|s| s.buttons == "a+b").context("no a+b strike")?;
        assert!(ab.then.len() == 1 && ab.then[0].damage == 30 && ab.live[1] < ab.then[0].live[0], "A+B's second hit: {ab:?}");
        // sword and pistol sword swing with a hand, the kick lands with a foot
        assert!(f.moves.strike(1).is_some_and(|s| [6, 10].contains(&s.bone)), "{:?}", f.moves.strikes);
        assert!(f.moves.strike(2).is_some_and(|s| [6, 10].contains(&s.bone)), "{:?}", f.moves.strikes);
        assert!(f.moves.strike(4).is_some_and(|s| [14, 17].contains(&s.bone)), "{:?}", f.moves.strikes);
        for m in f.motions.iter().filter(|m| m.index < fighters::SHARED) {
            assert!(m.frames.iter().all(|x| x.root.iter().all(|v| v.abs() < 10.)), "motion {} wanders off", m.index);
        }
        let w = guest::Guest::load(&root, 19)?.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Cervantes pose {:.1} cm", (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }

    /// Inferno (group 18, "The Hellfire of Despair"; his Museum profile gives no height) from your own disc:
    /// `OK_SC1_DISC=/path/disc.cdi cargo test -p kumite_game -- --ignored`. Like Edge Master he has no motion
    /// slot: the game's round set-up (1ST_READ.BIN 0x8c02f66a) runs him through the same picker, so he draws a
    /// lender each round from the same 17 fighters.
    #[test]
    #[ignore]
    fn inferno_borrows_a_moveset_each_round() -> Result<()> {
        use crate::crossover::Phase;
        use glam::Vec3;
        let Some(disc) = std::env::var_os("OK_SC1_DISC") else {
            return Ok(());
        };
        let root = std::env::temp_dir().join("ok_sc1_pack_test_f18");
        let disc = ok_converter_common::disc::Disc::open_path(Path::new(&disc))?;
        kumite_packs::soulcalibur1::convert(&disc, &ok_converter_common::io::StdFs(root.clone()), &|_| ())?;
        let human = kumite_fs::read(&root.join(DIR).join("HUMAN.DAT"))?;
        let lenders = borrow::Lenders::load(&root, &human, 18)?.context("Inferno borrows")?;
        assert_eq!(lenders.pool, [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 16, 17, 19]);
        for &l in &lenders.pool {
            let f = lenders.fighter(l, Some(&human)).with_context(|| format!("lender {l}"))?;
            assert_eq!((f.group, f.moves_of), (18, l));
            assert!(f.moves.known && f.motion(f.moves.stance).is_some() && f.moves.strikes.len() >= 3, "lender {l}: {:?}", f.moves);
            for s in &f.moves.strikes {
                assert!(f.motion(s.motion).is_some_and(|m| s.live[1] < m.frames.len() as u32), "lender {l}: {s:?}");
            }
        }
        let mut g = guest::Guest::load(&root, 18)?;
        let (a, b) = (Vec3::new(-1.5, 0., 0.), Vec3::new(1.5, 0., 0.));
        let other = kumite_sim::crossover::View { position: b, ..Default::default() };
        g.reset(a, b);
        for round in 0..8 {
            for _ in 0..30 + round * 7 {
                g.step(Default::default(), &other, Vec3::X, Phase::Fight);
            }
            g.reset(a, b);
        }
        assert_eq!(g.picks.len(), 9);
        assert!(g.picks.windows(2).all(|w| w[0] != w[1]), "{:?}", g.picks);
        assert_eq!(g.fighter.moves_of, *g.picks.last().context("a pick")?);
        println!("Inferno's lenders: {:?}", g.picks);
        let w = g.matrices();
        let y = |b: usize| w[b].w_axis.y;
        println!("Inferno pose (as {}) {:.1} cm", g.fighter.moves_of, (y(2) - (y(14) + y(17)) / 2.) * 100.);
        Ok(())
    }
}
