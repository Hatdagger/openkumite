//! Soulcalibur (Dreamcast, USA): a Cross-fight participant read from the player's own disc archives (the pack's
//! `sc1/HUMAN.DAT`) through ok_soulcalibur_dc_converter.
//!
//! The converter gives each fighter's skeleton and motions. What each motion is for (stance, walk, guard, each
//! attack and its live frames) is read from the pack's `sc1/moves/fNN.json`, which the per-fighter work derives
//! from the disc; without one the fighter stands in its first motion and cannot attack. Nothing here names a
//! fighter's moves.
pub mod guest;
pub mod moves;
pub mod rig;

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

/// A fighter as read from the pack: its first costume's skeleton and its motions.
pub struct Fighter {
    pub group: usize,
    pub rig: rig::Rig,
    pub motions: Vec<Motion>,
    pub moves: moves::Moves,
}

impl Fighter {
    pub fn load(root: &Path, group: usize) -> Result<Self> {
        let human = kumite_fs::read(&root.join(DIR).join("HUMAN.DAT")).context("Missing Soulcalibur HUMAN.DAT")?;
        let entries = ok_soulcalibur_dc_converter::olnk::entries(&human)?;
        let pkg = entries.get(group * fighters::SLOTS).with_context(|| format!("no Soulcalibur fighter {group}"))?;
        let costume = fighters::costume(pkg, group, 0)?;
        let mut skipped = 0;
        let motions = fighters::motions(&human, group, &mut |_, _| skipped += 1)?;
        if skipped > 0 {
            log::info!("Soulcalibur fighter {group}: {skipped} motions not read");
        }
        let moves = moves::Moves::load(root, group, &motions)?;
        Ok(Self { group, rig: rig::Rig::new(&costume.model), motions, moves })
    }

    /// Its motion by index in `HUMAN.DAT`'s table, if it was read.
    pub fn motion(&self, index: usize) -> Option<&Motion> {
        self.motions.iter().find(|m| m.index == index)
    }
}
