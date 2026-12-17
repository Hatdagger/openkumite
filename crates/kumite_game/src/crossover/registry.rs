//! Pack and controller selection shared by the launcher, CLI and peers.
//! Compatibility is a property of a controller, never a table of ordered pairs.
use super::Title;
use anyhow::{ensure, Context, Result};
use kumite_catalog::Part;

/// Only games with a Cross-fight controller are valid in the picker,
/// in command-line lineups or in peer selections.
pub fn titles() -> impl Iterator<Item = Title> {
    Title::ALL.into_iter().filter(|title| match title {
        Title::T3 | Title::Ttt | Title::T4 | Title::Vf4 | Title::Doa2 | Title::Br1 | Title::Br2 | Title::Br3 | Title::Tobal2 => true,
        Title::Sc2 => false,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub title: Title,
    pub name: String,
}
impl Choice {
    pub fn parse(value: &str) -> Result<Self> {
        let (kind, name) = value.split_once(':').context("expected game:fighter[:costume]")?;
        let title = Part::from_kind(kind).and_then(Title::from_part).with_context(|| format!("unknown game {kind}"))?;
        ensure!(titles().any(|game| game == title), "{kind} is available in standalone play only");
        ensure!(!name.trim().is_empty() && !name.contains(['/', '\\']) && name.split(':').all(|s| !s.is_empty() && s != "." && s != ".."), "invalid selection {value:?}");
        Ok(Self { title, name: name.into() })
    }
}

#[derive(Clone, Debug)]
pub struct Lineup {
    pub players: Vec<Choice>,
    pub stage: Choice,
}
impl Lineup {
    pub fn new(first: &str, second: &str, stage: &str) -> Result<Self> {
        let players = vec![Choice::parse(first)?, Choice::parse(second)?];
        ensure!(players[0].title != players[1].title, "select two different games for crossover");
        let stage = Self::arena(stage)?;
        Ok(Self { players, stage })
    }
    pub fn arena(stage: &str) -> Result<Choice> {
        let stage = Choice::parse(stage)?;
        ensure!(matches!(stage.title, Title::Ttt | Title::T4 | Title::Vf4 | Title::Doa2 | Title::Tobal2), "unsupported crossover arena {stage:?}");
        Ok(stage)
    }
    pub fn party(players: &[Choice], stage: &str) -> Result<Self> {
        ensure!((3..=super::party::MAX).contains(&players.len()), "expected three or four fighters");
        ensure!(players.iter().any(|p| p.title != players[0].title), "select at least two different games");
        for (i, p) in players.iter().enumerate() {
            ensure!(titles().any(|game| game == p.title), "standalone game in Cross-fight lineup");
            ensure!(!players[..i].contains(p), "this fighter and outfit are already selected");
        }
        Ok(Self { players: players.to_vec(), stage: Self::arena(stage)? })
    }
    pub fn packs(&self) -> Vec<Part> {
        let mut result = Vec::new();
        for title in self.players.iter().map(|p| p.title).chain([self.stage.title]) {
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
    fn standalone_games_cannot_enter_cross_fight() -> Result<()> {
        assert!(Title::ALL.contains(&Title::Sc2));
        assert!(!titles().any(|game| game == Title::Sc2));
        assert!(Choice::parse("sc2:TAKI").is_err());
        assert!(Lineup::arena("sc2:48").is_err());
        let guest = Choice { title: Title::Sc2, name: "TAKI".into() };
        let players = [Choice::parse("t4:Paul")?, Choice::parse("br3:Yugo")?, guest];
        assert!(Lineup::party(&players, "vf4:NOH").is_err());
        Ok(())
    }
    #[test]
    fn group_packs_include_guests_and_their_dependencies() -> Result<()> {
        let mut players = ["t4:Paul:1", "t4:Paul:2", "br1:FOX:1", "ttt:7:1"].map(Choice::parse).into_iter().collect::<Result<Vec<_>>>()?;
        let group = Lineup::party(&players, "vf4:NOH")?;
        assert_eq!(group.players, players);
        assert_eq!(group.packs(), [Part::T4, Part::Br2, Part::Br1, Part::Ttt, Part::Vf4]);
        players[3] = players[0].clone();
        assert!(Lineup::party(&players, "vf4:NOH").is_err());
        players[2] = Choice::parse("t4:Jin:1")?;
        assert!(Lineup::party(&players[..3], "vf4:NOH").is_err());
        Ok(())
    }
    #[test]
    fn every_mixed_pair_resolves_both_ways() -> Result<()> {
        assert!(Lineup::new("tobal2:Chuji", "t4:Jin", "tobal2:632").is_ok());
        for a in titles() {
            for b in titles() {
                let first = format!("{}:one", a.part().kind());
                let second = format!("{}:two:1", b.part().kind());
                let result = Lineup::new(&first, &second, "doa2:stage36");
                if a == b {
                    assert!(result.is_err());
                    continue;
                }
                let lineup = result?;
                assert_eq!(lineup.players.iter().map(|v| v.title).collect::<Vec<_>>(), [a, b]);
                let packs = lineup.packs();
                for p in Part::ALL {
                    assert_eq!(packs.contains(&p), [a.part(), b.part(), Part::Doa2].contains(&p) || p == Part::Br2 && [a, b].contains(&Title::Br1));
                }
            }
        }
        Ok(())
    }
}
