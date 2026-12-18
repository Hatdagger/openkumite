//! Round-end motion runs after the result has been latched. Never accept
//! new commands, spend round time or resolve new hits here.
use super::{Action, Fight, Vec3};

impl Fight {
    pub(super) fn finish_motion(&mut self) {
        if self.finished > 106 {
            return;
        }
        if self.freeze > 0 {
            self.freeze -= 1;
            return;
        }
        if self.pair.is_some() && !self.ring_out.contains(&true) {
            self.advance_pair(Default::default());
            return;
        }
        // The victim has left the platform. Release any remaining grab.
        if self.pair.take().is_some() {
            for p in &mut self.actors {
                p.set(Action::Recover);
                p.paired = None;
            }
        }
        let axis = (self.actors[1].position - self.actors[0].position).try_normalize().unwrap_or(Vec3::X);
        for (i, p) in self.actors.iter_mut().enumerate() {
            let toward = if i == 0 { axis } else { -axis };
            if self.ring_out[i] {
                // Keep the camera and the ground anchor on the ledge. The
                // renderer drops the body relative to that anchor.
                let t = self.finished as f32;
                p.fall_distance = (0.003 * t * t).min(10.);
                p.position -= toward * 0.018;
                p.frame = (p.frame + 1).min(p.clip().ticks - 1);
                continue;
            }
            if p.life == 0 {
                if p.action == Action::Down {
                    continue;
                }
                p.knockout();
            }
            let before = p.position;
            p.frame += 1;
            if !p.step_response(Default::default()) {
                if p.life == 0 {
                    p.knockout();
                } else if p.action == Action::Idle {
                    p.frame %= p.style.idle.ticks;
                } else if p.action.travel().is_some() || p.frame >= p.clip().ticks || p.action == Action::Recover && p.frame > 14 {
                    p.set(Action::Idle);
                }
            }
            if let Some(y) = self.arena.constrain(before, &mut p.position) {
                p.elevation = y;
            } else {
                p.position = before;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use kumite_sim::input::Pad;

    #[test]
    #[ignore = "requires the US export in OK_SC2"]
    fn decisive_hit_plays_out_without_changing_the_result() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [0, 2], 20)?;
        f.training = true;
        f.practice_distance(1.15)?;
        f.training = false;
        f.target_wins = 1;
        f.actors[1].life = 1;
        f.step([Pad { buttons: 1, ..Default::default() }, Pad::default()]);
        for _ in 0..60 {
            if f.result.is_some() {
                break;
            }
            f.step(Default::default());
        }
        assert_eq!(f.result, Some(0));
        let start = f.clone();
        for _ in 0..120 {
            f.step([Pad { buttons: 15, ..Default::default() }; 2]);
        }
        assert_eq!(f.time, start.time);
        assert_eq!(f.wins, [1, 0]);
        assert_eq!(f.actors.each_ref().map(|a| a.life), start.actors.each_ref().map(|a| a.life));
        assert!(f.actors[1].pose().pose.root.y < 0.5);
        assert_eq!(f.actors[1].action, Action::Down);
        Ok(())
    }

    #[test]
    #[ignore = "requires the US export in OK_SC2"]
    fn ring_out_drops_only_the_loser_and_reset_clears_the_offset() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("OK_SC2").unwrap());
        let mut f = Fight::on_stage(&root, [4, 15], 398)?;
        f.ring_out[0] = true;
        f.actors[0].life = 0;
        f.finish_tick();
        let mut replay = f.clone();
        for _ in 0..50 {
            f.step(Default::default());
            replay.step(Default::default());
            assert_eq!(f.actors[0].world(), replay.actors[0].world());
        }
        assert!(f.actors[0].fall_distance > 5.);
        assert_eq!(f.actors[1].fall_distance, 0.);
        assert_eq!(f.wins, [0, 1]);
        f.reset();
        assert_eq!(f.actors[0].fall_distance, 0.);
        Ok(())
    }
}
