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
        let forward = if seat == 0 { self.screen_right } else { -self.screen_right };
        self.intro_frames = match &mut self.fighters[seat] {
            Fighter::BloodyRoar(b) => b.entrance(position, self.screen_right.cross(Vec3::Y)),
            Fighter::Doa(d, _) => d.intro(position, -self.screen_right.cross(Vec3::Y)).clamp(1, 900),
            Fighter::Virtua(v) => v.fight.crossover_intro(&v.setup, position, 0).clamp(1, 900),
            Fighter::Tekken4(t) => {
                t.crossover_intro(position, forward);
                900
            }
            Fighter::Tekken(_, t) => {
                t.crossover_intro(position);
                90
            }
        };
        self.refresh();
    }

    pub(super) fn step_preparation(&mut self) {
        if self.phase_frame == 1 {
            // VF4's ready interval is 100 frames. T4's converted round-call
            // timeline controls its preparation; TTT uses its short native
            // round-start alias after the separate entrance presentation.
            self.ready_frames = 100;
            for f in &mut self.fighters {
                let frames = match f {
                    Fighter::Tekken4(t) => t.crossover_preparation_frames(),
                    Fighter::Tekken(_, t) => {
                        let f = &mut t.fight.fighters[0];
                        let alias = f.moveset.fixed.round_start[2];
                        if f.play_alias(alias) {
                            f.frame = 1;
                            f.current_move(&t.fight.data).frames.saturating_add(1).clamp(100, 900)
                        } else {
                            0
                        }
                    }
                    _ => 0,
                };
                self.ready_frames = self.ready_frames.max(frames);
            }
        }
        for (i, f) in self.fighters.iter_mut().enumerate() {
            let other = &self.views[1 - i];
            match f {
                Fighter::BloodyRoar(b) => b.pose_step(),
                Fighter::Doa(d, _) => d.pose_step(other),
                Fighter::Virtua(v) => v.fight.crossover_pose_step(&v.setup),
                Fighter::Tekken4(t) => {
                    t.crossover_step(Pad::default(), other, self.screen_right);
                    t.crossover_visual_step();
                }
                Fighter::Tekken(_, t) => t.crossover_step(Pad::default(), other),
            }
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
        for f in &mut self.fighters {
            if let Fighter::Tekken4(t) = f {
                t.sounds.clear();
            }
        }
        let seat = self.intro_seat;
        let mut finished = self.phase_frame >= self.intro_frames;
        let mut target = self.views[1 - seat].clone();
        target.position = self.views[seat].position + Vec3::Z * 2.;
        match &mut self.fighters[seat] {
            Fighter::BloodyRoar(b) => b.pose_step(),
            Fighter::Doa(d, _) => d.pose_step(&target),
            Fighter::Virtua(v) => v.fight.crossover_pose_step(&v.setup),
            Fighter::Tekken4(t) => finished = t.crossover_intro_step(&self.views[1 - seat], self.screen_right),
            Fighter::Tekken(_, t) => {
                t.crossover_step(Pad::default(), &target);
                t.step_camera_only();
            }
        }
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
