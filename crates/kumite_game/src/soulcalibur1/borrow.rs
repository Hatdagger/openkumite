//! Fighters who fight with another fighter's moves. Edge Master (and Inferno) have costumes but no motions or move
//! table of their own: in the game (`1ST_READ.BIN`, the picker at 0x8C095600) each round draws one of the other
//! characters at random, avoiding the recent draws (three quarters of the pool; Siegfried and Nightmare, and Rock
//! and Astaroth, count as one), and the borrower fights with that character's motions, moves and alternate flag on
//! its own skeleton. Here every lender counts as unlocked, so the pool is every fighter with motions of its own.
//!
//! The draw is deterministic (a seed from the fighter, its side and the frames the last round lasted), so rollback
//! and network play agree on it. Each lender is read from the pack the first time it is drawn and kept.
use super::Fighter;
use anyhow::{Context, Result};
use ok_soulcalibur_dc_converter::fighters;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

/// The fighters a borrowing fighter can take its moves from, read as they are drawn.
pub struct Lenders {
    root: PathBuf,
    /// the borrowing fighter's group
    pub group: usize,
    /// the lenders' groups
    pub pool: Vec<usize>,
    loaded: Vec<OnceLock<Option<Arc<Fighter>>>>,
}

impl Lenders {
    /// The lenders of fighter `group`, from the pack's `HUMAN.DAT` (`human`); `None` when it has moves of its own.
    pub fn load(root: &Path, human: &[u8], group: usize) -> Result<Option<Self>> {
        if !fighters::borrows(human, group)? {
            return Ok(None);
        }
        let pool = fighters::lenders(human)?;
        anyhow::ensure!(!pool.is_empty(), "Soulcalibur fighter {group} borrows moves, but no fighter has any");
        let loaded = pool.iter().map(|_| OnceLock::new()).collect();
        Ok(Some(Self { root: root.to_path_buf(), group, pool, loaded }))
    }

    /// The borrowing fighter's skeleton with lender `lender`'s motions and moves (`human`: `HUMAN.DAT`, when it was
    /// already read). `None` when `lender` is not in the pool or does not read.
    pub fn fighter(&self, lender: usize, human: Option<&[u8]>) -> Option<Arc<Fighter>> {
        let k = self.pool.iter().position(|&l| l == lender)?;
        self.loaded[k]
            .get_or_init(|| {
                let read = || -> Result<Fighter> {
                    let owned;
                    let human = match human {
                        Some(h) => h,
                        None => {
                            owned = kumite_fs::read(&self.root.join(super::DIR).join("HUMAN.DAT")).context("Missing Soulcalibur HUMAN.DAT")?;
                            &owned
                        }
                    };
                    Fighter::load_in(&self.root, human, self.group, lender)
                };
                read().map(Arc::new).map_err(|e| log::warn!("Soulcalibur fighter {}: cannot borrow fighter {lender}'s moves ({e:#})", self.group)).ok()
            })
            .clone()
    }

    /// The lender for the next round, after the earlier draws `recent` (oldest first), from `seed`.
    pub fn pick(&self, recent: &[usize], seed: u64) -> usize {
        let same = |a: usize, b: usize| a == b || fighters::SAME_STYLE.iter().any(|&(x, y)| (a, b) == (x, y) || (a, b) == (y, x));
        let skip = &recent[recent.len().saturating_sub(fighters::recent(self.pool.len()))..];
        let mut from: Vec<usize> = self.pool.iter().copied().filter(|&l| !skip.iter().any(|&r| same(l, r))).collect();
        if from.is_empty() {
            from = self.pool.iter().copied().filter(|&l| Some(&l) != recent.last()).collect();
        }
        if from.is_empty() {
            return self.pool[0];
        }
        from[(mix(seed) % from.len() as u64) as usize]
    }
}

/// A well-spread 64-bit hash of `x` (splitmix64's finaliser).
pub fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lenders(pool: Vec<usize>) -> Lenders {
        Lenders { root: PathBuf::new(), group: 15, loaded: pool.iter().map(|_| OnceLock::new()).collect(), pool }
    }

    #[test]
    fn draws_avoid_recent_picks_and_shared_styles() {
        let l = lenders(vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 16, 17, 19]);
        let mut picks = Vec::new();
        for round in 0..200u64 {
            let p = l.pick(&picks, mix(round));
            assert!(l.pool.contains(&p));
            let n = fighters::recent(l.pool.len());
            let window = &picks[picks.len().saturating_sub(n)..];
            assert!(!window.contains(&p), "round {round}: {p} again after {window:?}");
            // Siegfried and Nightmare (6, 16), Rock and Astaroth (7, 17) count as one
            for (a, b) in fighters::SAME_STYLE {
                assert!(!(p == a && window.contains(&b) || p == b && window.contains(&a)), "round {round}: {p} after {window:?}");
            }
            picks.push(p);
        }
        // every lender comes up
        for f in &l.pool {
            assert!(picks.contains(f), "{f} never drawn");
        }
        assert_eq!(l.pick(&picks, 7), l.pick(&picks, 7), "the same seed draws the same lender");
    }

    #[test]
    fn a_small_pool_still_changes_lender() {
        let l = lenders(vec![3, 4]);
        assert_eq!(l.pick(&[3], 1), 4);
        assert_eq!(l.pick(&[4], 1), 3);
        assert_eq!(lenders(vec![3]).pick(&[3], 1), 3);
    }
}
