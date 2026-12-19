//! Native entrance poses run before the round clock and input scripts start.
use super::*;

impl Match {
    pub fn intro_focus(&self) -> Option<usize> {
        (self.state.phase == Phase::Intro).then_some(self.state.intro_seat)
    }

    pub fn start_intros(&mut self) {
        self.reset_round();
        self.start_intro(0);
    }

    // Anchor travelling solo motions at the centre of enclosed DOA2
    // arenas, clear of custom spawns on sloped decking or against a fence.
    pub fn solo_origin(&self) -> Vec3 {
        let mid = self.state.spawn[0].midpoint(self.state.spawn[1]);
        if self.state.doa2_cage.is_some() {
            Vec3::Y * self.state.doa2_ground.as_ref().map_or(mid.y, |g| g.height(0., 0.))
        } else {
            mid
        }
    }

    fn start_intro(&mut self, seat: usize) {
        self.state.phase = Phase::Intro;
        self.state.phase_frame = 0;
        self.state.intro_seat = seat;
        let position = self.solo_origin();
        let forward = if seat == 0 { self.state.screen_right } else { -self.state.screen_right };
        self.state.intro_frames = match &mut self.fighters[seat] {
            Fighter::Soul(b) => b.pose(position, forward, false),
            Fighter::Tobal(b) => {
                b.pose(position, forward, false);
                60
            }
            Fighter::Soul1(b) => {
                b.pose(position, forward, false);
                60
            }
            Fighter::Psx(b) => b.pose(position, forward, false),
            Fighter::BloodyRoar(b) => b.entrance(position, self.state.screen_right.cross(Vec3::Y)),
            Fighter::Doa(d, _) => d.intro(position, -self.state.screen_right.cross(Vec3::Y)).clamp(1, 900),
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
        if self.state.phase_frame == 1 {
            // VF4's ready interval is 100 frames. T4's converted round-call
            // timeline controls its preparation; TTT uses its short native
            // round-start alias after the separate entrance presentation.
            self.state.ready_frames = 100;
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
                self.state.ready_frames = self.state.ready_frames.max(frames);
            }
        }
        for (i, f) in self.fighters.iter_mut().enumerate() {
            let other = &self.state.views[1 - i];
            match f {
                Fighter::Soul(b) => b.step(Pad::default(), other, self.state.screen_right, Phase::Ready),
                Fighter::Tobal(b) => b.step(Pad::default(), other, self.state.screen_right, Phase::Ready),
                Fighter::Soul1(b) => b.step(Pad::default(), other, self.state.screen_right, Phase::Ready),
                Fighter::Psx(b) => b.step(Pad::default(), other, self.state.screen_right, Phase::Ready),
                Fighter::BloodyRoar(b) => b.pose_step(),
                Fighter::Doa(d, _) => d.pose_step(other),
                Fighter::Virtua(v) => v.fight.crossover_pose_step(&v.setup),
                Fighter::Tekken4(t) => {
                    t.crossover_step(Pad::default(), other, self.state.screen_right);
                    t.crossover_visual_step();
                }
                Fighter::Tekken(_, t) => t.crossover_step(Pad::default(), other),
            }
        }
        self.refresh();
        // No contact pass, pad processing or clock tick until both source
        // preparations have played. The following step accepts the first input.
        if self.state.phase_frame >= self.state.ready_frames {
            self.state.phase = Phase::Fight;
            self.state.phase_frame = 0;
        }
    }

    pub(super) fn step_intro(&mut self) {
        for f in &mut self.fighters {
            if let Fighter::Tekken4(t) = f {
                t.sounds.clear();
            }
        }
        let seat = self.state.intro_seat;
        let mut finished = self.state.phase_frame >= self.state.intro_frames;
        let mut target = self.state.views[1 - seat].clone();
        target.position = self.state.views[seat].position + Vec3::Z * 2.;
        match &mut self.fighters[seat] {
            Fighter::Soul(b) => b.step(Pad::default(), &target, self.state.screen_right, Phase::Intro),
            Fighter::Tobal(b) => b.step(Pad::default(), &target, self.state.screen_right, Phase::Intro),
            Fighter::Soul1(b) => b.step(Pad::default(), &target, self.state.screen_right, Phase::Intro),
            Fighter::Psx(b) => b.step(Pad::default(), &target, self.state.screen_right, Phase::Intro),
            Fighter::BloodyRoar(b) => b.pose_step(),
            Fighter::Doa(d, _) => d.pose_step(&target),
            Fighter::Virtua(v) => v.fight.crossover_pose_step(&v.setup),
            Fighter::Tekken4(t) => finished = t.crossover_intro_step(&self.state.views[1 - seat], self.state.screen_right),
            Fighter::Tekken(_, t) => {
                t.crossover_step(Pad::default(), &target);
                t.step_camera_only();
            }
        }
        self.refresh();
        if finished {
            self.finish_intro()
        }
    }
    pub(super) fn finish_intro(&mut self) {
        if self.state.intro_seat == 0 {
            self.start_intro(1);
        } else {
            self.reset_round();
        }
    }
}
