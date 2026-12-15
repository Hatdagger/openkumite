//! Round-result poses and the time-up loser-to-winner camera sequence.
use super::*;
use crate::tekken;
use kumite_sim::camera::{EndCam, Subject};

impl Match {
    /// Paired celebrations keep the defeated fighter visible and animated.
    pub fn result_paired(&self) -> bool {
        self.result_pair.is_some() && matches!(self.phase, Phase::Result | Phase::Over)
    }

    fn result_partner_pose(&mut self) {
        if let (Some((source, target)), Some(t)) = (&self.result_pair, &self.t4) {
            let (pose, place) = t.crossover_pose(1);
            let world: Vec<_> = pose.into_iter().map(|m| place * m).collect();
            self.pose_override[1] = Some(target.map(source, &world));
            if let (Some(contact), Some(loser)) = (&mut self.result_contact, &self.pose_override[1]) {
                let (pose, place) = t.crossover_pose(0);
                let world: Vec<_> = pose.into_iter().map(|m| place * m).collect();
                let mut pose = contact.apply(&t.characters[0], &world, loser);
                t.crossover_helpers(&mut pose);
                self.pose_override[0] = Some(pose);
            }
            let partner = t.crossover_partner_view();
            self.views[1].position = partner.position;
            self.views[1].forward = partner.forward;
        }
    }

    pub fn result_focus(&self) -> Option<usize> {
        if !matches!(self.phase, Phase::Result | Phase::Over) {
            return None;
        }
        self.winner.map(|w| if self.phase_frame < self.timeout_loser_frames { 1 - w } else { w })
    }

    pub(super) fn begin_result(&mut self) {
        self.result_pair = None;
        self.result_contact = None;
        self.tekken.display = None;
        if let Some(fences) = self.after_fences.take() {
            self.virtua.crossover_restore_fences(fences);
        }
        if let Some(f) = self.after_replay.take() {
            self.virtua.f[0] = f;
        }
        if let (Some(b), Some(state)) = (&mut self.br3, self.br3_after_replay.take()) {
            b.state = state;
        }
        if let (Some(d), Some(shown)) = (&mut self.doa2, self.doa2_after_replay.take()) {
            super::doa2_show(&mut d.f, shown);
        }
        if let (Some(t), Some(f)) = (&mut self.t4, self.t4_after_replay.take()) {
            t.crossover_restore(&f);
        }
        self.release_grapple();
        self.pair = None;
        self.pose_override = [None, None];
        self.pose_fade = None;
        self.phase = Phase::Result;
        self.phase_frame = 0;
        self.timeout_loser_frames = 0;
        self.result_camera = None;
        self.action_camera = None;
        self.loser_camera = None;
        self.refresh();
        self.result_frames = 180;
        if self.clock == 0 {
            if let Some(w) = self.winner {
                let loser = 1 - w;
                self.timeout_loser_frames = if let (1, Some(b)) = (loser, &mut self.br3) {
                    b.stance();
                    180
                } else if self.doa2_seat() == Some(loser) {
                    // DOA2 has no time-up loser pose: it keeps standing
                    180
                } else if loser == 1 {
                    self.virtua.crossover_defeat(&self.setup).clamp(90, 360)
                } else if let Some(t) = &mut self.t4 {
                    t.crossover_defeat().clamp(90, 360)
                } else {
                    let alias = self.tekken.camera.data().end.motions.lose_time_up;
                    self.tekken.fight.fighters[0].play_alias(alias);
                    180
                };
                self.result_frames = self.timeout_loser_frames + 600;
                let subject = self.result_subject(loser);
                self.loser_camera = Some(EndCam::loser(self.tekken.camera.data(), &subject, false, &mut |_| 0));
                self.update_loser_camera(loser);
                return;
            }
            // A time-up draw has no winner shot. Both native stances keep moving.
            let views = self.views.clone();
            if let Some(d) = self.doa2.as_mut().filter(|_| self.br3.is_some()) {
                d.release(views[0].position, views[0].forward, views[0].health, false);
            } else if let Some(t) = &mut self.t4 {
                t.crossover_release(views[0].position, views[0].forward, views[0].health, false);
            } else {
                self.tekken.fight.crossover_release(views[0].position, views[0].forward, views[0].health, false);
            }
            if let Some(b) = &mut self.br3 {
                b.stance();
            } else if let Some(d) = &mut self.doa2 {
                d.release(views[1].position, views[1].forward, views[1].health, false);
            } else {
                self.virtua.crossover_release(&self.setup, views[1].position, views[1].forward, views[1].health, false);
            }
        }
        self.start_winner_pose();
    }

    fn start_winner_pose(&mut self) {
        self.result_camera = None;
        self.loser_camera = None;
        let Some(w) = self.winner else { return };
        let origin = self.solo_origin();
        let frames = if let (1, Some(b)) = (w, &mut self.br3) {
            b.victory(origin, self.screen_right.cross(Vec3::Y), self.wins[1] >= self.rounds)
        } else if let (true, Some(d)) = (self.doa2_seat() == Some(w), &mut self.doa2) {
            d.victory(self.wins[w] as usize).clamp(180, 600)
        } else if w == 1 {
            self.virtua.crossover_victory(&self.setup, self.wins[1] as usize).clamp(180, 600)
        } else if let Some(t) = &mut self.t4 {
            let (frames, paired) = t.crossover_victory(&self.views[1]);
            if paired && self.br3.is_none() {
                self.result_pair = Some((super::retarget::Rig::character(&t.characters[1], Some(t.crossover_scale())), super::retarget::Rig::vf4(&self.setup.fighters[0].joints)));
                match super::result_contact::ContactPose::new(&t.characters[0], &self.setup.fighters[0]) {
                    Ok(contact) => self.result_contact = Some(contact),
                    Err(e) => log::warn!("Cannot fit paired victory contacts: {e}"),
                }
            }
            frames
        } else if let Some(r) = &self.tekken.rounds {
            let pick = self.wins.iter().sum::<u32>() as usize % 4;
            let alias = r.win_pose(pick, self.tekken.bodies[0].model_record, self.frame);
            // Tag sets the solo winner's heading from the stage light before
            // starting the camera, independent of the defeated opponent.
            self.tekken.pose_places(0, false, [alias; 2]);
            if self.doa2_cage.is_some() {
                self.tekken.fight.fighters[0].position = origin.with_y(0.) * tekken::UNITS;
                self.tekken.fight.fighters[0].floor = origin.y * tekken::UNITS;
            }
            let cam = EndCam::winner(self.tekken.camera.data(), &self.tekken.subject(0), self.wins[0] % 2 == 1, 0, &mut |_| 0);
            self.tekken.camera_mode = tekken::CameraMode::End { cam, who: 0 };
            self.tekken.step_camera_only();
            self.tekken.fight.fighters[0].current_move(&self.tekken.fight.data).frames.clamp(180, 600)
        } else {
            180
        };
        self.result_frames = self.phase_frame + frames;
        self.refresh();
        self.result_partner_pose();
    }

    fn result_subject(&self, seat: usize) -> Subject {
        let pose = self.own_world_pose(seat);
        let (hip, chest) = if self.doa2_seat() == Some(seat) {
            // the DOA2 costume's bones 2 (pelvis) and 0 (chest)
            (Some(2), Some(0))
        } else if seat == 1 {
            let j = &self.setup.fighters[0].joints;
            (j.iter().position(|j| j.name == "k_kosi"), j.iter().position(|j| j.name == "k_mune"))
        } else if let Some(t) = &self.t4 {
            let n = &t.characters[0].nodes;
            (n.iter().position(|n| n.name == "bone_012"), n.iter().position(|n| n.name == "bone_001"))
        } else {
            (Some(self.tekken.bodies[0].root), Some(self.tekken.bodies[0].chest))
        };
        let point = |slot: Option<usize>, height| slot.and_then(|s| pose.get(s)).map_or(self.views[seat].position + Vec3::Y * height, |m| m.w_axis.truncate());
        let floor = Vec3::Y * self.spawn[seat].y;
        let p = (point(hip, 0.9) - floor) * tekken::UNITS;
        let chest = (point(chest, 1.3) - floor) * tekken::UNITS;
        let f = self.views[seat].forward;
        Subject {
            root: [p.x.round() as i64, -(p.y.round() as i64), -(p.z.round() as i64)],
            chest: -(chest.y.round() as i64),
            front: self.tekken.camera.data().ratan2((f.x * 4096.0) as i64, (-f.z * 4096.0) as i64) & 0xfff,
            large: false,
        }
    }

    fn update_loser_camera(&mut self, seat: usize) {
        let p = self.result_subject(seat);
        if let Some(cam) = &mut self.loser_camera {
            let mut view = cam.step(self.tekken.camera.data(), &p);
            view.eye[1] -= (self.spawn[seat].y * tekken::UNITS).round() as i64;
            self.result_camera = Some(view);
        }
    }

    fn step_result_pose(&mut self, seat: usize) {
        if let (1, Some(b)) = (seat, &mut self.br3) {
            b.pose_step();
        } else if let (true, Some(d)) = (self.doa2_seat() == Some(seat), &mut self.doa2) {
            d.pose_step(&self.views[1 - seat]);
        } else if seat == 1 {
            self.virtua.crossover_pose_step(&self.setup);
        } else if let Some(t) = &mut self.t4 {
            if self.result_pair.is_some() {
                t.crossover_victory_pair_step();
            } else {
                t.crossover_pose_step(&self.views[1], self.screen_right);
            }
        } else {
            let f = &self.tekken.fight.fighters[0];
            if self.winner.is_none() || f.frame + 1 < f.current_move(&self.tekken.fight.data).frames {
                self.tekken.crossover_step(Pad::default(), &self.views[1]);
            }
        }
    }

    pub(super) fn step_result(&mut self) {
        if let Some(t) = &mut self.t4 {
            t.sounds.clear();
        }
        if self.timeout_loser_frames > 0 && self.phase_frame == self.timeout_loser_frames {
            self.start_winner_pose();
            // The incoming BR3 clip and its sound cues start at tick zero.
            if self.winner == Some(1) && self.br3.is_some() {
                return;
            }
        }
        if let Some(focus) = self.result_focus() {
            self.step_result_pose(focus);
            // a knocked-out DOA2 fighter goes on with the game's K.O. scene: she ends her collapse and lies
            if let (Some(i), Some(d)) = (self.doa2_seat(), &mut self.doa2)
                && i != focus
                && self.views[i].health == 0
            {
                d.pose_step(&self.views[focus]);
            }
            if self.phase_frame < self.timeout_loser_frames {
                self.update_loser_camera(focus);
            } else if focus == 0 && self.t4.is_none() && self.doa2_seat() != Some(0) {
                self.tekken.step_camera_only();
            }
        } else {
            self.step_result_pose(0);
            if let Some(b) = &mut self.br3 {
                b.pose_step();
            } else if let Some(d) = &mut self.doa2 {
                d.pose_step(&self.views[0]);
            } else {
                self.virtua.crossover_step(&self.setup, Buttons::default(), &self.views[0], self.screen_right);
            }
        }
        self.refresh();
        self.result_partner_pose();
        if self.phase_frame >= self.result_frames {
            if self.wins.iter().any(|&n| n >= self.rounds) {
                self.phase = Phase::Over;
                log::info!("crossover match over at frame {}, score {:?}", self.frame, self.wins);
            } else {
                self.reset_round();
            }
        }
    }
}
