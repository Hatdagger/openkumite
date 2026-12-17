//! A bounded local replay made from the same checkpoints used for rollback.
//! Neither playing nor skipping it advances the match, CPU or audio clock.
use super::Fight;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Replay {
    states: VecDeque<Fight>,
    cursor: Option<usize>,
}
impl Replay {
    const TICKS: usize = 84;
    pub fn capture(&mut self, fight: &Fight) {
        if self.states.back().is_some_and(|s| s.round != fight.round) {
            self.states.clear();
        }
        if fight.finished > 36 {
            return;
        }
        if self.states.len() == Self::TICKS {
            self.states.pop_front();
        }
        self.states.push_back(fight.clone());
        if fight.finished == 36 && fight.match_over() && fight.actors.iter().any(|a| a.life == 0) {
            self.cursor = Some(0);
        }
    }
    pub fn current(&self) -> Option<(&Fight, f32)> {
        let frame = self.cursor? / 2;
        Some((self.states.get(frame)?, frame as f32 / self.states.len().max(1) as f32))
    }
    pub fn tick(&mut self) -> bool {
        let Some(t) = self.cursor else { return false };
        self.cursor = (t + 1 < self.states.len() * 2).then_some(t + 1);
        true
    }
    pub fn skip(&mut self) -> bool {
        self.cursor.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a US export in OK_SC2"]
    fn finish_replay_preserves_live_state_and_cannot_repeat_on_skip() -> anyhow::Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        let mut tape = Replay::default();
        for _ in 0..100 {
            f.step(Default::default());
            tape.capture(&f);
        }
        f.actors[1].life = 0;
        f.target_wins = 1;
        for _ in 0..37 {
            f.step(Default::default());
            tape.capture(&f);
        }
        assert_eq!(tape.states.len(), Replay::TICKS);
        assert!(tape.current().unwrap().0.result.is_none());
        let mut count = 0;
        while tape.tick() {
            count += 1;
        }
        assert_eq!(count, 2 * Replay::TICKS);
        assert_eq!(f.finished, 36);
        assert_eq!(f.wins, [1, 0]);
        tape.cursor = Some(0);
        assert!(tape.skip());
        assert!(!tape.tick());
        Ok(())
    }
}
