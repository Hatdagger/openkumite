//! What a fighter's motions are for, from the pack's `sc1/moves/fNN.json` (derived from the player's disc by the
//! per-fighter work; see the converter's notes). Motion numbers index `HUMAN.DAT`'s motion table.
//!
//! ```json
//! {"stance": 0, "walk_forward": 0, "walk_back": 0, "guard": 0, "hit": 0, "down": 0,
//!  "strikes": [{"buttons": "a", "motion": 0, "live": [8, 12], "damage": 20, "level": "high", "bone": 6}]}
//! ```
//!
//! `buttons`: `a`, `b`, `k` or a `+` join of them (horizontal, vertical, kick: Cross-fight's buttons 1, 2 and 3, as
//! the Soulcalibur II fighters take them; button 4 guards); `live`: the first and last frames that can hit; `bone`: the driven bone whose end is the hitting point;
//! `then` (optional): the strike's later hits on the same motion, each `{"live", "damage", "level", "bone"}`.
use anyhow::{Context, Result};
use ok_soulcalibur_dc_converter::motion::Motion;
use serde::Deserialize;

/// Cross-fight's guard button bit (button 4, G), as the Soulcalibur II fighters take it.
pub const GUARD: u8 = 8;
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
    /// later hits of a strike that hits more than once, in order
    #[serde(default)]
    pub then: Vec<Hit>,
    /// the strikes a press during this one chains into (strings), read from the strike's own follow-up list
    #[serde(default)]
    pub next: Vec<Strike>,
}

/// One hit of a strike: when it can land, how hard, how high and with which bone.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Hit {
    pub live: [u32; 2],
    pub damage: i32,
    #[serde(default = "mid")]
    pub level: String,
    #[serde(default)]
    pub bone: usize,
}

impl Strike {
    /// Every hit of the strike, the first one first.
    pub fn hits(&self) -> impl Iterator<Item = Hit> + '_ {
        std::iter::once(Hit { live: self.live, damage: self.damage, level: self.level.clone(), bone: self.bone }).chain(self.then.iter().cloned())
    }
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

    /// The strike the pressed buttons (Cross-fight bits: A 1, B 2, K 4) start, the most buttons first.
    pub fn strike(&self, buttons: u8) -> Option<&Strike> {
        pick(&self.strikes, buttons)
    }
}

/// A strike's button bits (Cross-fight: A 1, B 2, K 4).
fn bits(s: &Strike) -> u8 {
    s.buttons.split('+').map(str::trim).fold(0u8, |acc, b| {
        acc | match b {
            "a" => 1,
            "b" => 2,
            "k" => 4,
            _ => 0,
        }
    })
}

/// The strike in `list` the pressed buttons start, the most buttons first.
pub fn pick(list: &[Strike], buttons: u8) -> Option<&Strike> {
    list.iter().filter(|s| bits(s) != 0 && buttons & bits(s) == bits(s)).max_by_key(|s| bits(s).count_ones())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_hits_follow_the_first() -> Result<()> {
        let s: Strike = serde_json::from_str(
            r#"{"buttons": "a+b", "motion": 3, "live": [5, 6], "damage": 10, "level": "high", "bone": 6,
                "then": [{"live": [9, 11], "damage": 4, "bone": 10}]}"#,
        )?;
        let hits: Vec<_> = s.hits().map(|h| (h.live, h.damage, h.level, h.bone)).collect();
        assert_eq!(hits, vec![([5, 6], 10, "high".into(), 6), ([9, 11], 4, "mid".into(), 10)]);
        let old: Strike = serde_json::from_str(r#"{"buttons": "a", "motion": 1, "live": [1, 2], "damage": 1}"#)?;
        assert_eq!(old.hits().count(), 1);
        Ok(())
    }

    #[test]
    fn strikes_by_buttons() {
        let s = |b: &str, m| Strike { buttons: b.into(), motion: m, live: [1, 2], damage: 1, level: mid(), bone: 0, then: Vec::new(), next: Vec::new() };
        let moves = Moves { strikes: vec![s("a", 1), s("b", 2), s("a+b", 3)], ..Default::default() };
        assert_eq!(moves.strike(1).map(|s| s.motion), Some(1));
        assert_eq!(moves.strike(3).map(|s| s.motion), Some(3));
        assert_eq!(moves.strike(4), None);
    }
}
