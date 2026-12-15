//! Pack and controller selection shared by the launcher, CLI and peers.
//! Compatibility is a property of a controller, never a table of ordered pairs.
use super::Title;
use anyhow::{ensure, Context, Result};
use kumite_catalog::Part;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub title: Title,
    pub name: String,
}
impl Choice {
    pub fn parse(value: &str) -> Result<Self> {
        let (kind, name) = value.split_once(':').context("expected game:fighter[:costume]")?;
        let title = Part::from_kind(kind).and_then(Title::from_part).with_context(|| format!("unknown game {kind}"))?;
        ensure!(!name.trim().is_empty() && !name.contains(['/', '\\']) && name.split(':').all(|s| !s.is_empty() && s != "." && s != ".."), "invalid selection {value:?}");
        Ok(Self { title, name: name.into() })
    }
}

#[derive(Clone, Debug)]
pub struct Lineup {
    pub players: [Choice; 2],
    pub stage: Choice,
}
impl Lineup {
    pub fn new(first: &str, second: &str, stage: &str) -> Result<Self> {
        let players = [Choice::parse(first)?, Choice::parse(second)?];
        ensure!(players[0].title != players[1].title, "select two different games for crossover");
        let stage = Choice::parse(stage)?;
        ensure!(matches!(stage.title, Title::Ttt | Title::T4 | Title::Vf4 | Title::Doa2), "unsupported crossover arena {stage:?}");
        Ok(Self { players, stage })
    }
    pub fn packs(&self) -> Vec<Part> {
        let mut result = Vec::new();
        for title in [self.players[0].title, self.players[1].title, self.stage.title] {
            if title == Title::Br1 && !result.contains(&Part::Br2) {
                result.push(Part::Br2);
            }
            if !result.contains(&title.part()) {
                result.push(title.part());
            }
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_mixed_pair_resolves_both_ways() -> Result<()> {
        for a in Title::ALL {
            for b in Title::ALL {
                let first = format!("{}:one", a.part().kind());
                let second = format!("{}:two:1", b.part().kind());
                let result = Lineup::new(&first, &second, "doa2:stage36");
                if a == b {
                    assert!(result.is_err());
                    continue;
                }
                let lineup = result?;
                assert_eq!(lineup.players.each_ref().map(|v| v.title), [a, b]);
                let packs = lineup.packs();
                for p in Part::ALL {
                    assert_eq!(packs.contains(&p), [a.part(), b.part(), Part::Doa2].contains(&p) || p == Part::Br2 && [a, b].contains(&Title::Br1));
                }
            }
        }
        Ok(())
    }
}
