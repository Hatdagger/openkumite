//! What a fighter's motions are for, from the pack's `sc1/moves/fNN.json` (derived from the player's disc by the
//! per-fighter work; see the converter's notes). Motion numbers index `HUMAN.DAT`'s motion table.
//!
//! ```json
//! {"stance": 0, "walk_forward": 0, "walk_back": 0, "guard": 0, "hit": 0, "down": 0,
//!  "strikes": [{"buttons": "a", "motion": 0, "live": [8, 12], "damage": 20, "level": "high", "bone": 6}]}
//! ```
//!
//! `buttons`: `a`, `b`, `k` or a `+` join of them (horizontal, vertical, kick: Cross-fight's punch, kick and fourth
//! button); `live`: the first and last frames that can hit; `bone`: the driven bone whose end is the hitting point.
use anyhow::{Context, Result};
use ok_soulcalibur_dc_converter::motion::Motion;
use serde::Deserialize;
use std::path::Path;

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Strike {
    pub buttons: String,
    pub motion: usize,
    pub live: [u32; 2],
    pub damage: i32,
    #[serde(default = "mid")]
    pub level: String,
    #[serde(default)]
    pub bone: usize,
}
fn mid() -> String {
    "mid".into()
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Moves {
    pub stance: usize,
    pub walk_forward: Option<usize>,
    pub walk_back: Option<usize>,
    pub guard: Option<usize>,
    pub hit: Option<usize>,
    pub down: Option<usize>,
    pub strikes: Vec<Strike>,
    /// Whether the table was read (false: the fighter only stands).
    #[serde(skip)]
    pub known: bool,
}

impl Moves {
    pub fn load(root: &Path, group: usize, motions: &[Motion]) -> Result<Self> {
        let path = root.join(super::DIR).join(format!("moves/f{group:02}.json"));
        let Ok(bytes) = kumite_fs::read(&path) else {
            log::warn!("Soulcalibur fighter {group}: no move table at {}; it only stands", path.display());
            let stance = motions.first().map_or(0, |m| m.index);
            return Ok(Self { stance, ..Default::default() });
        };
        let mut m: Self = serde_json::from_slice(&bytes).with_context(|| format!("invalid {}", path.display()))?;
        let has = |k: usize| motions.iter().any(|x| x.index == k);
        anyhow::ensure!(has(m.stance), "{}: stance motion {} was not read", path.display(), m.stance);
        for k in [m.walk_forward, m.walk_back, m.guard, m.hit, m.down].into_iter().flatten().chain(m.strikes.iter().map(|s| s.motion)) {
            anyhow::ensure!(has(k), "{}: motion {k} was not read", path.display());
        }
        m.known = true;
        Ok(m)
    }

    /// The strike the pressed buttons (Cross-fight bits: punch 2, kick 4, fourth 8) start, the most buttons first.
    pub fn strike(&self, buttons: u8) -> Option<&Strike> {
        let bits = |s: &Strike| {
            s.buttons.split('+').map(str::trim).fold(0u8, |acc, b| {
                acc | match b {
                    "a" => 2,
                    "b" => 4,
                    "k" => 8,
                    _ => 0,
                }
            })
        };
        self.strikes.iter().filter(|s| bits(s) != 0 && buttons & bits(s) == bits(s)).max_by_key(|s| bits(s).count_ones())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strikes_by_buttons() {
        let s = |b: &str, m| Strike { buttons: b.into(), motion: m, live: [1, 2], damage: 1, level: mid(), bone: 0 };
        let moves = Moves { strikes: vec![s("a", 1), s("b", 2), s("a+b", 3)], ..Default::default() };
        assert_eq!(moves.strike(2).map(|s| s.motion), Some(1));
        assert_eq!(moves.strike(6).map(|s| s.motion), Some(3));
        assert_eq!(moves.strike(8), None);
    }
}
