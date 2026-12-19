//! Round-result poses and the time-up loser-to-winner camera sequence.
use super::*;
use crate::tekken;
use kumite_sim::camera::{EndCam, Subject};

/// Frames of the fade out of a round's result and into the next round.
pub const ROUND_FADE: u32 = 20;

impl Match {
    /// Paired celebrations keep the defeated fighter visible and animated.
    pub fn result_paired(&self) -> bool {
        self.state.result_pair.is_some() && matches!(self.state.phase, Phase::Result | Phase::Over)
    }

    fn result_partner_pose(&mut self) {
        let Some(w) = self.state.winner else { return };
        if let (Some((source, target)), Fighter::Tekken4(t)) = (&self.state.result_pair, &self.fighters[w]) {
            let (pose, place) = t.crossover_pose(1);
            let world: Vec<_> = pose.into_iter().map(|m| place * m).collect();
            let mut partner = target.map(source, &world);
            self.fighters[1 - w].finish_paired_skin(&mut partner);
            self.state.pose_override[1 - w] = Some(partner);
            if let (Some(contact), Some(loser)) = (&mut self.state.result_contact, &self.state.pose_override[1 - w]) {
                let (pose, place) = t.crossover_pose(0);
                let world: Vec<_> = pose.into_iter().map(|m| place * m).collect();
                let mut pose = contact.apply(&t.characters[0], &world, loser);
                t.crossover_helpers(&mut pose);
                self.state.pose_override[w] = Some(pose);
            }
            let partner = t.crossover_partner_view();
            self.state.views[1 - w].position = partner.position;
            self.state.views[1 - w].forward = partner.forward;
        }
    }

    /// How dark the screen is between rounds (0 clear, 1 black): the held victory pose fades out over the result's
    /// last [`ROUND_FADE`] frames and the next round's preparation fades in, so the reset to the starting places is
    /// not seen. Presentation only: the first round, the match's end and a skipped result do not fade out.
    pub fn round_fade(&self) -> f32 {
        let n = ROUND_FADE as f32;
        match self.state.phase {
            Phase::Result if self.state.wins.iter().all(|&w| w < self.state.rounds) => {
                let left = self.state.result_frames.saturating_sub(self.state.phase_frame);
                (1.0 - left as f32 / n).clamp(0.0, 1.0)
            }
            Phase::Ready if self.state.wins != [0, 0] => (1.0 - self.state.phase_frame as f32 / n).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    pub fn result_focus(&self) -> Option<usize> {
        if !matches!(self.state.phase, Phase::Result | Phase::Over) {
            return None;
        }
        self.state.winner.map(|w| if self.state.phase_frame < self.state.timeout_loser_frames { 1 - w } else { w })
    }

    pub(super) fn begin_result(&mut self) {
        self.state.result_pair = None;
        self.state.result_contact = None;
        self.finish_replay();
        self.release_grapple();
        self.state.pair = None;
        self.state.pose_override = [None, None];
        self.state.pose_fade = None;
        self.state.phase = Phase::Result;
        self.state.phase_frame = 0;
        self.state.timeout_loser_frames = 0;
        self.state.result_camera = None;
        self.state.fight_camera = None;
        self.state.action_camera = None;
        self.state.loser_camera = None;
        self.refresh();
        self.state.result_frames = 180;
        self.state.victory_steps = u32::MAX;
        if self.state.clock == 0 {
            if let Some(w) = self.state.winner {
                let loser = 1 - w;
                self.state.timeout_loser_frames = match &mut self.fighters[loser] {
                    Fighter::Soul(_) | Fighter::Tobal(_) | Fighter::Soul1(_) => 90,
                    Fighter::Psx(_) => 90,
                    Fighter::BloodyRoar(b) => {
                        b.stance();
                        180
                    }
                    Fighter::Doa(..) => 180,
                    Fighter::Virtua(v) => v.fight.crossover_defeat(&v.setup).clamp(90, 360),
                    Fighter::Tekken4(t) => t.crossover_defeat().clamp(90, 360),
                    Fighter::Tekken(_, t) => {
                        let alias = t.camera.data().end.motions.lose_time_up;
                        t.fight.fighters[0].play_alias(alias);
                        180
                    }
                };
                self.state.result_frames = self.state.timeout_loser_frames + 600;
                self.state.loser_data = self
                    .fighters
                    .iter()
                    .find_map(|f| if let Fighter::Tekken(_, g) = f { Some(g.camera.data().clone()) } else { None })
                    .or_else(|| kumite_sim::camera::CameraData::provisional().ok().map(Arc::new));
                if let Some(data) = &self.state.loser_data {
                    let subject = self.result_subject(loser, data);
                    self.state.loser_camera = Some(EndCam::loser(data, &subject, false, &mut |_| 0));
                    self.update_loser_camera(loser);
                }
                return;
            }
            // A time-up draw has no winner shot. Both native stances keep moving.
            for (f, view) in self.fighters.iter_mut().zip(&self.state.views) {
                if let Fighter::BloodyRoar(b) = f {
                    b.stance();
                } else {
                    f.release(view);
                }
            }
        }
        self.start_winner_pose();
    }

    fn start_winner_pose(&mut self) {
        self.state.result_camera = None;
        self.state.loser_camera = None;
        let Some(w) = self.state.winner else { return };
        let origin = self.solo_origin();
        let [left, right] = &mut self.fighters;
        let (own, other) = if w == 0 { (left, right) } else { (right, left) };
        // (frames the result lasts, and how long the victory motion itself plays: its last frame is held after that, so
        // a short celebration does not fall back into the fighting stance before the next round)
        let (frames, motion) = match own {
            Fighter::Soul(b) => {
                let n = b.pose(origin, self.state.screen_right.cross(Vec3::Y), true);
                (n, n)
            }
            Fighter::Tobal(b) => {
                b.pose(origin, self.state.screen_right.cross(Vec3::Y), true);
                (60, u32::MAX)
            }
            Fighter::Psx(b) => {
                let n = b.pose(origin, self.state.screen_right.cross(Vec3::Y), true);
                (n, n)
            }
            Fighter::BloodyRoar(b) => (b.victory(origin, self.state.screen_right.cross(Vec3::Y), self.state.wins[w] >= self.state.rounds), u32::MAX),
            Fighter::Doa(d, _) => {
                let n = d.victory(self.state.wins[w] as usize);
                (n.clamp(180, 600), n)
            }
            Fighter::Virtua(v) => {
                let n = v.fight.crossover_victory(&v.setup, self.state.wins[w] as usize);
                (n.clamp(180, 600), n)
            }
            Fighter::Soul1(b) => {
                b.pose(origin, self.state.screen_right.cross(Vec3::Y), true);
                (60, u32::MAX)
            }
            Fighter::Tekken4(t) => {
                let (frames, paired) = t.crossover_victory(&self.state.views[1 - w]);
                if paired && let Some(target) = other.rig(0) {
                    self.state.result_pair = Some((retarget::Rig::character(&t.characters[1], Some(t.crossover_scale())), target));
                    if let Fighter::Virtua(v) = other {
                        match result_contact::ContactPose::new(&t.characters[0], &v.setup.fighters[0]) {
                            Ok(contact) => self.state.result_contact = Some(contact),
                            Err(e) => log::warn!("Cannot fit paired victory contacts: {e}"),
                        }
                    }
                }
                // (T4 holds its own last frame and keeps its result camera moving: crossover_pose_step)
                (frames, u32::MAX)
            }
            Fighter::Tekken(_, t) => {
                if let Some(r) = &t.rounds {
                    let pick = self.state.wins.iter().sum::<u32>() as usize % 4;
                    let alias = r.win_pose(pick, t.bodies[0].model_record, self.state.frame);
                    // Tag sets the solo winner's heading from the stage light before
                    // starting the camera, independent of the defeated opponent.
                    t.pose_places(0, false, [alias; 2]);
                    if self.state.doa2_cage.is_some() {
                        t.fight.fighters[0].position = origin.with_y(0.) * tekken::UNITS;
                        t.fight.fighters[0].floor = origin.y * tekken::UNITS;
                    }
                    let cam = EndCam::winner(t.camera.data(), &t.subject(0), self.state.wins[w] % 2 == 1, 0, &mut |_| 0);
                    t.camera_mode = tekken::CameraMode::End { cam, who: 0 };
                    t.step_camera_only();
                    // (step_result_pose already holds a Tekken winner's last frame)
                    (t.fight.fighters[0].current_move(&t.fight.data).frames.clamp(180, 600), u32::MAX)
                } else {
                    (180, u32::MAX)
                }
            }
        };
        self.state.result_frames = self.state.phase_frame + frames;
        // (a motion of n frames ends on its nth step: n - 1 steps show its last frame)
        self.state.victory_steps = if motion == u32::MAX { u32::MAX } else { motion.saturating_sub(1) };
        self.refresh();
        self.result_partner_pose();
    }

    fn result_subject(&self, seat: usize, data: &kumite_sim::camera::CameraData) -> Subject {
        let pose = self.own_world_pose(seat);
        let (hip, chest) = match &self.fighters[seat] {
            Fighter::Doa(..) => (Some(2), Some(0)),
            Fighter::Virtua(v) => {
                let j = &v.setup.fighters[0].joints;
                (j.iter().position(|j| j.name == "k_kosi"), j.iter().position(|j| j.name == "k_mune"))
            }
            Fighter::Tekken4(t) => {
                let n = &t.characters[0].nodes;
                (n.iter().position(|n| n.name == "bone_012"), n.iter().position(|n| n.name == "bone_001"))
            }
            Fighter::Tekken(_, t) => (Some(t.bodies[0].root), Some(t.bodies[0].chest)),
            Fighter::Soul(_) | Fighter::Tobal(_) | Fighter::Soul1(_) | Fighter::Psx(_) | Fighter::BloodyRoar(_) => (None, None),
        };
        let point = |slot: Option<usize>, height| slot.and_then(|s| pose.get(s)).map_or(self.state.views[seat].position + Vec3::Y * height, |m| m.w_axis.truncate());
        let floor = Vec3::Y * self.state.spawn[seat].y;
        let p = (point(hip, 0.9) - floor) * tekken::UNITS;
        let chest = (point(chest, 1.3) - floor) * tekken::UNITS;
        let f = self.state.views[seat].forward;
        Subject {
            root: [p.x.round() as i64, -(p.y.round() as i64), -(p.z.round() as i64)],
            chest: -(chest.y.round() as i64),
            front: data.ratan2((f.x * 4096.0) as i64, (-f.z * 4096.0) as i64) & 0xfff,
            large: false,
        }
    }

    fn update_loser_camera(&mut self, seat: usize) {
        let Some(data) = &self.state.loser_data else { return };
        let p = self.result_subject(seat, data);
        if let Some(cam) = &mut self.state.loser_camera {
            let mut view = cam.step(data, &p);
            view.eye[1] -= (self.state.spawn[seat].y * tekken::UNITS).round() as i64;
            self.state.result_camera = Some(view);
        }
    }

    fn step_result_pose(&mut self, seat: usize) {
        let other = &self.state.views[1 - seat];
        match &mut self.fighters[seat] {
            Fighter::Soul(b) => b.step(Pad::default(), other, self.state.screen_right, Phase::Result),
            Fighter::Tobal(b) => b.step(Pad::default(), other, self.state.screen_right, Phase::Result),
            Fighter::Soul1(b) => b.step(Pad::default(), other, self.state.screen_right, Phase::Result),
            Fighter::Psx(b) => b.step(Pad::default(), other, self.state.screen_right, Phase::Result),
            Fighter::BloodyRoar(b) => b.pose_step(),
            Fighter::Doa(d, _) => d.pose_step(other),
            Fighter::Virtua(v) => {
                if self.state.winner.is_none() {
                    v.fight.crossover_step(&v.setup, Buttons::default(), other, self.state.screen_right);
                } else {
                    v.fight.crossover_pose_step(&v.setup);
                }
            }
            Fighter::Tekken4(t) => {
                if self.state.result_pair.is_some() {
                    t.crossover_victory_pair_step();
                } else {
                    t.crossover_pose_step(other, self.state.screen_right);
                }
            }
            Fighter::Tekken(_, t) => {
                let f = &t.fight.fighters[0];
                if self.state.winner.is_none() || f.frame + 1 < f.current_move(&t.fight.data).frames {
                    t.crossover_step(Pad::default(), other);
                }
            }
        }
    }

    pub(super) fn step_result(&mut self, skip: bool) {
        if skip {
            // A timeout's defeat and victory are separate scenes. Preserve
            // the normal score check and round handoff at the end.
            self.state.phase_frame =
                if self.state.timeout_loser_frames > 0 && self.state.phase_frame <= self.state.timeout_loser_frames { self.state.timeout_loser_frames } else { self.state.result_frames };
        }
        for f in &mut self.fighters {
            if let Fighter::Tekken4(t) = f {
                t.sounds.clear();
            }
        }
        if self.state.timeout_loser_frames > 0 && self.state.phase_frame == self.state.timeout_loser_frames {
            self.start_winner_pose();
            // The incoming BR3 clip and its sound cues start at tick zero.
            if self.state.winner.is_some_and(|w| self.fighters[w].title() == Title::Br3) {
                return;
            }
        }
        if let Some(focus) = self.result_focus() {
            if self.state.winner != Some(focus) || self.state.victory_steps > 0 {
                self.step_result_pose(focus);
                if self.state.winner == Some(focus) && self.state.victory_steps != u32::MAX {
                    self.state.victory_steps -= 1;
                }
            }
            // a knocked-out DOA2 fighter goes on with the game's K.O. scene: she ends her collapse and lies
            if self.state.views[1 - focus].health == 0
                && let Fighter::Doa(d, _) = &mut self.fighters[1 - focus]
            {
                d.pose_step(&self.state.views[focus]);
            }
            if self.state.phase_frame < self.state.timeout_loser_frames {
                self.update_loser_camera(focus);
            } else if let Fighter::Tekken(_, t) = &mut self.fighters[focus] {
                t.step_camera_only();
            }
        } else {
            self.step_result_pose(0);
            self.step_result_pose(1);
        }
        self.refresh();
        self.result_partner_pose();
        if self.state.phase_frame >= self.state.result_frames {
            if self.state.wins.iter().any(|&n| n >= self.state.rounds) {
                self.state.phase = Phase::Over;
                log::info!("crossover match over at frame {}, score {:?}", self.state.frame, self.state.wins);
            } else {
                self.reset_round();
            }
        }
    }
}
