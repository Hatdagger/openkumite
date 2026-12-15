//! Native entrance poses run before the round clock and input scripts start.
use super::*;

impl Match {
    pub fn intro_focus(&self) -> Option<usize> {
        (self.phase == Phase::Intro).then_some(self.intro_seat)
    }

    pub fn start_intros(&mut self) {
        self.reset_round();
        self.start_intro(0);
    }

    // Anchor travelling solo motions at the centre of enclosed DOA2
    // arenas, clear of custom spawns on sloped decking or against a fence.
    pub fn solo_origin(&self) -> Vec3 {
        let mid = self.spawn[0].midpoint(self.spawn[1]);
        if self.doa2_cage.is_some() {
            Vec3::Y * self.doa2_ground.as_ref().map_or(mid.y, |g| g.height(0., 0.))
        } else {
            mid
        }
    }

    fn start_intro(&mut self, seat: usize) {
        self.phase = Phase::Intro;
        self.phase_frame = 0;
        self.intro_seat = seat;
        let position = self.solo_origin();
        self.intro_frames = if let (1, Some(b)) = (seat, &mut self.br3) {
            b.entrance(position, self.screen_right.cross(Vec3::Y))
        } else if let (true, Some(d)) = (self.doa2_seat() == Some(seat), &mut self.doa2) {
            d.intro(position, -self.screen_right.cross(Vec3::Y)).clamp(1, 900)
        } else if seat == 1 {
            self.virtua.crossover_intro(&self.setup, position, 0).clamp(1, 900)
        } else if let Some(t) = &mut self.t4 {
            t.crossover_intro(position, self.screen_right);
            900
        } else {
            let f = &mut self.tekken.fight.fighters[0];
            f.position = position.with_y(0.0) * crate::UNITS;
            f.floor = position.y * crate::UNITS;
            let alias = f.moveset.fixed.round_start[0];
            f.play_alias(alias);
            // Starting a move normally turns toward the fight opponent. The
            // native team entrance instead faces the director's fixed shot.
            f.yaw = 0.0;
            f.root_yaw = 0.0;
            let frames = i64::from(f.current_move(&self.tekken.fight.data).frames.min(255));
            let start = self
                .tekken
                .camera
                .data()
                .team_intro
                .as_ref()
                .and_then(|t| self.tekken.characters[0].and_then(|c| t.start_frames.get(usize::try_from(c).ok()?)))
                .and_then(|l| l.iter().find(|e| e[0] == alias as i64))
                .map_or(1, |e| e[1]);
            f.frame = (if frames < start + 90 { frames - 90 } else { start }).max(1) as u32;
            let base = [(position.x * crate::UNITS) as i64, -((position.y + 1.425) * crate::UNITS) as i64, -(position.z * crate::UNITS) as i64];
            if let Some(shot) = kumite_sim::camera::Shot::team(self.tekken.camera.data(), base, 0, false) {
                self.tekken.camera_mode = crate::CameraMode::Shot { shot, follow: None };
                self.tekken.step_camera_only();
            }
            90
        };
        self.refresh();
    }

    pub(super) fn step_preparation(&mut self) {
        if self.phase_frame == 1 {
            // VF4's ready interval is 100 frames. T4's converted round-call
            // timeline controls its preparation; TTT uses its short native
            // round-start alias after the separate entrance presentation.
            self.ready_frames = 100;
            if let Some(t) = &self.t4 {
                self.ready_frames = self.ready_frames.max(t.crossover_preparation_frames());
            } else if self.doa2_seat() != Some(0) {
                let f = &mut self.tekken.fight.fighters[0];
                let alias = f.moveset.fixed.round_start[2];
                if f.play_alias(alias) {
                    f.frame = 1;
                    self.ready_frames = f.current_move(&self.tekken.fight.data).frames.saturating_add(1).clamp(100, 900);
                }
            }
        }
        if let Some(d) = self.doa2.as_mut().filter(|_| self.br3.is_some()) {
            d.pose_step(&self.views[1]);
        } else if let Some(t) = &mut self.t4 {
            t.crossover_step(Pad::default(), &self.views[1], self.screen_right);
            t.crossover_visual_step();
        } else {
            self.tekken.crossover_step(Pad::default(), &self.views[1]);
        }
        if let Some(b) = &mut self.br3 {
            b.pose_step();
        } else if let Some(d) = &mut self.doa2 {
            d.pose_step(&self.views[0]);
        } else {
            self.virtua.crossover_pose_step(&self.setup);
        }
        self.refresh();
        // No contact pass, pad processing or clock tick until both source
        // preparations have played. The following step accepts the first input.
        if self.phase_frame >= self.ready_frames {
            self.phase = Phase::Fight;
            self.phase_frame = 0;
        }
    }

    pub(super) fn step_intro(&mut self) {
        if let Some(t) = &mut self.t4 {
            t.sounds.clear();
        }
        let seat = self.intro_seat;
        let finished = if let (true, Some(d)) = (self.doa2_seat() == Some(seat), &mut self.doa2) {
            let mut target = self.views[1 - seat].clone();
            target.position = self.views[seat].position + Vec3::Z * 2.0;
            d.pose_step(&target);
            self.phase_frame >= self.intro_frames
        } else if seat == 1 {
            if let Some(b) = &mut self.br3 {
                b.pose_step();
            } else {
                self.virtua.crossover_pose_step(&self.setup);
            }
            self.phase_frame >= self.intro_frames
        } else if let Some(t) = &mut self.t4 {
            t.crossover_intro_step(&self.views[1], self.screen_right)
        } else {
            let mut target = self.views[1].clone();
            target.position = self.views[0].position + Vec3::Z * 2.0;
            self.tekken.crossover_step(Pad::default(), &target);
            self.tekken.step_camera_only();
            self.phase_frame >= self.intro_frames
        };
        self.refresh();
        if finished {
            if self.intro_seat == 0 {
                self.start_intro(1);
            } else {
                self.reset_round();
            }
        }
    }
}
