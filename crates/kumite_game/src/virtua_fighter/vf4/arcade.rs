//! Native Arcade progression. Tables come from cpu_mode_data_tbl and
//! rank_diff_tbl; transitions follow game_judge_init (SLUS-20616 0x22a4b0).
//! Presentation, CPU decisions and match simulation live outside this module.
use anyhow::{ensure, Context, Result};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bout {
    pub opponent: String,
    pub stage: String,
    pub rank: usize,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    fn fixture() -> Value {
        serde_json::from_str(include_str!("../../../tests/vf4/evo_arcade.json")).unwrap()
    }
    fn campaign(v: &Value, course: usize) -> Arcade {
        Arcade::new(&v["arcade"], &v["manifest"], &v["stages"], "AKI", course, 2).unwrap()
    }

    #[test]
    fn all_courses_reach_dural_then_stop() {
        let v = fixture();
        let first = [("AOI", "NOH"), ("SAR", "ROM"), ("PAI", "SUI"), ("LIO", "CAS")];
        for (course, (fighter, stage)) in first.into_iter().enumerate() {
            let mut a = campaign(&v, course);
            assert_eq!((&*a.bout().unwrap().opponent, &*a.bout().unwrap().stage), (fighter, stage));
            assert_eq!(a.bout().unwrap().rank, 3);
            for chapter in 0..11 {
                assert_eq!(a.chapter(), chapter);
                if chapter == 10 {
                    assert_eq!((&*a.bout().unwrap().opponent, &*a.bout().unwrap().stage), ("DUR", "DUR"));
                }
                for _ in 0..100 {
                    a.fight_frame();
                }
                a.finish_match(true);
                a.finish_match(true); // duplicate end notification must not skip a chapter
                assert_eq!(a.chapter(), chapter + 1);
                a.begin_bout();
            }
            assert_eq!(a.state(), State::Cleared);
            assert_eq!(a.total_frames, 1100);
            assert!(a.bout().is_none());
            assert!(!a.retry());
        }
    }

    #[test]
    fn retry_preserves_opponent_and_includes_failed_attempt_time() {
        let v = fixture();
        let mut a = campaign(&v, 1);
        for _ in 0..123 {
            a.fight_frame();
        }
        a.finish_match(true);
        a.begin_bout();
        let b = a.bout().unwrap().clone();
        for _ in 0..456 {
            a.fight_frame();
        }
        a.finish_match(false);
        for _ in 0..598 {
            a.continue_frame();
        }
        assert_eq!(a.state(), State::Continue { frames: 1 });
        assert!(a.retry());
        a.begin_bout();
        assert_eq!(a.chapter(), 1);
        assert_eq!(a.bout(), Some(&b));
        for _ in 0..7 {
            a.fight_frame();
        }
        a.finish_match(true);
        assert_eq!(a.total_frames, 586);
        a.begin_bout();
        a.finish_match(false);
        for _ in 0..599 {
            a.continue_frame();
        }
        assert_eq!(a.state(), State::GameOver);
        assert!(!a.retry());
        assert!(!a.return_to_menu());
        for _ in 0..419 {
            a.continue_frame();
        }
        assert!(!a.return_to_menu());
        a.continue_frame();
        assert!(a.return_to_menu());
    }

    #[test]
    fn time_changes_dural_music_not_access() {
        let v = fixture();
        let mut a = campaign(&v, 0);
        for _ in 0..10 {
            a.finish_match(true);
            a.begin_bout();
        }
        a.total_frames = 32400;
        assert!(!a.slow_dural_music());
        a.total_frames += 1;
        assert!(a.slow_dural_music());
        assert_eq!(a.bout().unwrap().opponent, "DUR");
    }

    #[test]
    fn incomplete_pack_is_rejected_before_starting() {
        let mut v = fixture();
        v["manifest"]["fighters"].as_array_mut().unwrap().retain(|f| f["dir"] != "DUR");
        assert!(Arcade::new(&v["arcade"], &v["manifest"], &v["stages"], "AKI", 0, 2).is_err());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    NextBout,
    Fighting,
    Continue { frames: u32 },
    Cleared,
    GameOver,
}

pub struct Arcade {
    bouts: Vec<Bout>,
    pub player: String,
    pub course: usize,
    chapter: usize,
    state: State,
    /// All completed matches contribute to total_time, including losses.
    pub total_frames: u64,
    chapter_frames: u64,
    game_over_frames: u32,
}

impl Arcade {
    pub fn new(table: &Value, manifest: &Value, stages: &Value, player: &str, course: usize, difficulty: usize) -> Result<Self> {
        ensure!(table["format"] == "vf4evo_arcade", "unknown Arcade table format");
        let fighters = manifest["fighters"].as_array().context("fighter manifest missing")?;
        ensure!(fighters.iter().any(|f| f["dir"] == player), "unknown Arcade player {player}");
        let course_data = table["courses"].get(course).context("Arcade course out of range")?;
        let rows = course_data["fights"].as_array().context("Arcade fights missing")?;
        ensure!(rows.len() == 11, "Evolution Arcade requires eleven fights");
        let ranks = table["rank_by_difficulty_and_stage"].get(difficulty).context("Arcade difficulty out of range")?;
        let mut bouts = Vec::with_capacity(rows.len());
        for (chapter, row) in rows.iter().enumerate() {
            let char_id = row["character"].as_u64().context("Arcade character ID missing")?;
            let opponent = fighters.iter().find(|f| f["char_id"] == char_id).and_then(|f| f["dir"].as_str()).context("Arcade opponent missing from pack")?;
            let stage_id = row["stage"].as_u64().context("Arcade stage ID missing")? as usize;
            let stage = stages["stages"][stage_id]["code"].as_str().context("Arcade stage missing")?;
            ensure!(manifest["stages"].as_array().is_some_and(|s| s.iter().any(|s| s["code"] == stage)), "Arcade stage {stage} has no model");
            let rank = ranks[chapter].as_u64().context("Arcade rank missing")? as usize;
            ensure!(rank <= 30, "invalid Arcade CPU rank {rank}");
            bouts.push(Bout { opponent: opponent.to_owned(), stage: stage.to_owned(), rank });
        }
        Ok(Self { bouts, player: player.to_owned(), course, chapter: 0, state: State::Fighting, total_frames: 0, chapter_frames: 0, game_over_frames: 0 })
    }

    pub fn state(&self) -> State {
        self.state
    }
    pub fn chapter(&self) -> usize {
        self.chapter
    }
    pub fn bout(&self) -> Option<&Bout> {
        self.bouts.get(self.chapter)
    }

    /// Advance during active fight time only, excluding entrances, K.O. and replay.
    pub fn fight_frame(&mut self) {
        if self.state == State::Fighting {
            self.chapter_frames += 1;
        }
    }

    /// Consume a completed match once. Dural is always fight eleven, independent
    /// of elapsed time; the nine-minute threshold changes its music instead.
    pub fn finish_match(&mut self, won: bool) {
        if self.state != State::Fighting {
            return;
        }
        // 0x22a470..0x22a4ac accumulates before branching on the winner.
        // Live loss/retry retained 185 frames with the chapter still zero.
        self.total_frames += self.chapter_frames;
        self.chapter_frames = 0;
        if won {
            self.chapter += 1;
            self.state = if self.chapter == self.bouts.len() { State::Cleared } else { State::NextBout };
        } else {
            // continue_init 0x226d60 loads float 599; display clamps seconds to 9.
            self.state = State::Continue { frames: 599 };
        }
    }

    pub fn retry(&mut self) -> bool {
        if !matches!(self.state, State::Continue { .. }) {
            return false;
        }
        self.chapter_frames = 0;
        self.state = State::NextBout;
        true
    }

    pub fn begin_bout(&mut self) {
        if self.state == State::NextBout {
            self.state = State::Fighting;
        }
    }

    pub fn continue_frame(&mut self) {
        if let State::Continue { frames } = self.state {
            if frames <= 1 {
                self.state = State::GameOver;
                // gameover_init_wait (0x2269a4) installs float 420. The first
                // displayed frame reads 419 after the ordinary timer update.
                self.game_over_frames = 420;
            } else {
                self.state = State::Continue { frames: frames - 1 };
            }
        } else if self.state == State::GameOver {
            self.game_over_frames = self.game_over_frames.saturating_sub(1);
        }
    }

    pub fn return_to_menu(&self) -> bool {
        self.state == State::GameOver && self.game_over_frames == 0
    }

    pub fn slow_dural_music(&self) -> bool {
        self.chapter == 10 && self.total_frames >= 32401
    }
}
